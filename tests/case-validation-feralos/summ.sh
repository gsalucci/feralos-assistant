#!/bin/sh
# One line per record: case, action, status, code, message start, seconds. Usage: summ.sh records.jsonl [module]
jq -r --arg m "${2:-}" 'select($m=="" or .module==$m) | [.case_id,.action,.outcome.status,(.outcome.code//""),(.outcome.message|.[0:120]|gsub("\n";" ")),((.seconds*10|floor)/10)]|@tsv' "$1"
