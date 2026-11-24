"""Low-rank adapter fine-tuning of the Hammer base weights, then merge, GGUF and Q4_K_M.

BASE, REVISION, NAME and OUT (the output folder) come from the environment; the defaults are the Hammer values.
Runs only inside the image of training/Containerfile; training/run.sh starts it.
Reads /work/set/train.jsonl and valid.jsonl (written by `evalrun trainset`), writes /work/out/.
Design note: docs/designs/training.md.
"""

import json
import math
import os
import random
import shutil
import subprocess
import time

import torch
from peft import LoraConfig, PeftModel, get_peft_model
from transformers import AutoModelForCausalLM, AutoTokenizer

BASE = os.environ.get("BASE", "MadeAgents/Hammer2.1-1.5b")
REVISION = os.environ.get("REVISION", "62c20f5e1bfa567e9cb37fffe72428bfbf98270e")
NAME = os.environ.get("NAME", "Hammer2.1-1.5b-feralos")
SEED = 1
EPOCHS = 1  # round two: every frame comes about five times with other values in one pass
BATCH = 2  # sequences per step; 8 steps are accumulated into one update of 16 sequences
ACCUMULATE = 8
RATE = 1e-4
WARMUP = 0.03
RANK, ALPHA, DROPOUT = 16, 32, 0.05
TARGETS = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"]
MAX_TOKENS = 1024
THREADS = 12

DRY = os.environ.get("DRY") == "1"  # two steps on the processor: proves the pipeline, trains nothing
OUT = "/work/dry-out" if DRY else os.environ.get("OUT", "/work/out")
DEVICE = "cpu" if DRY else "cuda"


def load(path, tok):
    """Each line as (token ids, labels): the loss counts the answer and its end mark only."""
    rows = []
    for line in open(path, encoding="utf-8"):
        messages = json.loads(line)["messages"]
        prompt = tok.apply_chat_template(messages[:2], tokenize=False, add_generation_prompt=True, enable_thinking=False)
        answer = messages[2]["content"] + tok.eos_token
        # the product's server renders the same template: prompt and answer must be its prefix
        assert tok.apply_chat_template(messages, tokenize=False, enable_thinking=False).startswith(prompt + answer)
        p = tok(prompt, add_special_tokens=False).input_ids
        a = tok(answer, add_special_tokens=False).input_ids
        assert len(p) + len(a) <= MAX_TOKENS, f"{len(p) + len(a)} tokens"
        rows.append((p + a, [-100] * len(p) + a, messages))
    return rows


def batches(rows, rng):
    """Shuffled, then sorted by length inside blocks of 64 batches, so that padding stays small."""
    rows = rows[:]
    rng.shuffle(rows)
    out = []
    block = BATCH * 64
    for i in range(0, len(rows), block):
        part = sorted(rows[i : i + block], key=lambda r: len(r[0]))
        out += [part[j : j + BATCH] for j in range(0, len(part), BATCH)]
    rng.shuffle(out)
    return out


def loss_of(core, batch, pad):
    """Cross entropy over the answer tokens; the output layer runs on those positions only."""
    width = max(len(r[0]) for r in batch)
    ids = torch.tensor([r[0] + [pad] * (width - len(r[0])) for r in batch], device=DEVICE)
    labels = torch.tensor([r[1] + [-100] * (width - len(r[1])) for r in batch], device=DEVICE)
    mask = torch.tensor([[1] * len(r[0]) + [0] * (width - len(r[0])) for r in batch], device=DEVICE)
    hidden = core.model(input_ids=ids, attention_mask=mask).last_hidden_state
    keep = labels[:, 1:] != -100
    logits = core.lm_head(hidden[:, :-1][keep])
    return torch.nn.functional.cross_entropy(logits.float(), labels[:, 1:][keep])


def validate(model, core, tok, rows):
    """Mean loss, and the share of answers generated exactly (greedy, as the product asks)."""
    model.eval()
    total, exact = 0.0, 0
    with torch.no_grad(), torch.autocast(DEVICE, dtype=torch.bfloat16, enabled=not DRY):
        for r in rows:
            total += loss_of(core, [r], tok.pad_token_id).item()
            n = r[1].count(-100)
            got = model.generate(
                input_ids=torch.tensor([r[0][:n]], device=DEVICE),
                max_new_tokens=96,
                do_sample=False,
                pad_token_id=tok.pad_token_id,
            )
            exact += tok.decode(got[0][n:], skip_special_tokens=True).strip() == r[2][2]["content"]
    model.train()
    return total / len(rows), exact / len(rows)


def fetch():
    """The one step with a network: the base weights of the pinned revision, into HF_HOME."""
    from huggingface_hub import snapshot_download

    print(snapshot_download(BASE, revision=REVISION), flush=True)


def main():
    if os.environ.get("FETCH") == "1":
        return fetch()
    # training/run.sh starts every other step without a network: a run by hand must not reach one
    assert os.environ.get("HF_HUB_OFFLINE") == "1", "start through training/run.sh (offline)"
    torch.manual_seed(SEED)
    torch.set_num_threads(THREADS)
    rng = random.Random(SEED)
    tok = AutoTokenizer.from_pretrained(BASE, revision=REVISION)
    train, valid = load("/work/set/train.jsonl", tok), load("/work/set/valid.jsonl", tok)
    tokens = sum(len(r[0]) for r in train)
    print(f"{len(train)} training lines, {tokens} tokens, longest {max(len(r[0]) for r in train)}; "
          f"{len(valid)} validation lines", flush=True)
    if DRY:
        train, valid = train[: 2 * BATCH * ACCUMULATE], valid[:2]

    dtype = torch.float32 if DRY else torch.bfloat16
    base = AutoModelForCausalLM.from_pretrained(BASE, revision=REVISION, torch_dtype=dtype).to(DEVICE)
    model = get_peft_model(base, LoraConfig(
        r=RANK, lora_alpha=ALPHA, lora_dropout=DROPOUT, target_modules=TARGETS, task_type="CAUSAL_LM"))
    model.print_trainable_parameters()
    core = model.get_base_model()
    weights = [p for p in model.parameters() if p.requires_grad]
    optimizer = torch.optim.AdamW(weights, lr=RATE, weight_decay=0.0)
    epochs = 1 if DRY else EPOCHS
    updates = epochs * math.ceil(len(train) / (BATCH * ACCUMULATE))
    schedule = torch.optim.lr_scheduler.LambdaLR(optimizer, lambda u: min(
        (u + 1) / max(1, WARMUP * updates), 0.5 * (1 + math.cos(math.pi * u / updates))))

    started, seen, step = time.time(), 0, 0
    model.train()
    for epoch in range(epochs):
        for batch in batches(train, rng):
            with torch.autocast(DEVICE, dtype=torch.bfloat16, enabled=not DRY):
                loss = loss_of(core, batch, tok.pad_token_id)
            (loss / ACCUMULATE).backward()
            seen += sum(len(r[0]) for r in batch)
            step += 1
            if step % ACCUMULATE == 0:
                torch.nn.utils.clip_grad_norm_(weights, 1.0)
                optimizer.step()
                schedule.step()
                optimizer.zero_grad(set_to_none=True)
            if step % (20 * ACCUMULATE) == 0 or DRY:
                rate = seen / (time.time() - started)
                left = (epochs * tokens - seen) / rate / 60
                print(f"epoch {epoch + 1} step {step} loss {loss.item():.4f} "
                      f"{rate:.0f} tokens per second, about {left:.0f} minutes left", flush=True)
        loss, exact = validate(model, core, tok, valid)
        print(f"epoch {epoch + 1}: validation loss {loss:.4f}, answers exactly right "
              f"{exact:.1%} of {len(valid)}", flush=True)
    if DEVICE == "cuda":
        print(f"peak graphics memory {torch.cuda.max_memory_allocated() / 2**30:.1f} GiB", flush=True)

    os.makedirs(OUT, exist_ok=True)
    model.save_pretrained(f"{OUT}/adapter")
    del model, core, base, optimizer
    if DEVICE == "cuda":
        torch.cuda.empty_cache()

    # merged in 32-bit floats on the processor: the adapter's small changes would be rounded away
    # in the 16-bit weights the card trains with
    base = AutoModelForCausalLM.from_pretrained(BASE, revision=REVISION, torch_dtype=torch.float32)
    merged = PeftModel.from_pretrained(base, f"{OUT}/adapter").merge_and_unload()
    merged.half().save_pretrained(f"{OUT}/merged")
    tok.save_pretrained(f"{OUT}/merged")
    del merged, base
    f16, final = f"{OUT}/{NAME}.f16.gguf", f"{OUT}/{NAME}.Q4_K_M.gguf"
    subprocess.run(["python", "/opt/llama.cpp/convert_hf_to_gguf.py", f"{OUT}/merged",
                    "--outtype", "f16", "--outfile", f16], check=True)
    subprocess.run(["llama-quantize", f16, final, "Q4_K_M", str(THREADS)], check=True)
    os.remove(f16)
    shutil.rmtree(f"{OUT}/merged")
    print(f"written: {final} ({os.path.getsize(final) / 2**20:.0f} MiB); adapter kept in {OUT}/adapter")


if __name__ == "__main__":
    main()
