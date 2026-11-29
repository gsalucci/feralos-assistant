//! The templates data: `data/tools.json` (what each action takes), `data/templates/structure.json`
//! (what does not depend on a language) and `data/templates/<language>.json` (every word a person
//! reads). Loaded into one [`Catalog`]. Loading never judges the content; `rules` does.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{json, Value};

/// Argument values by name: only the arguments that are sent.
pub type Args = BTreeMap<String, Value>;

/// One typed action: the wire name and the arguments that are sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub action: String,
    pub args: Args,
}

/// One value of a fixed list or flag, with the words that select it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: Value,
    pub label: String,
    /// The listed cue words and the words of the label, minus the stopwords.
    pub cues: Vec<String>,
    /// The entries of the action's verb family that say this value as they order the action
    /// (`deactivate`, `bring down`: off), from `verbs` of the language file (`order::order`).
    pub verbs: Vec<String>,
    /// The phrases an order says this value with (`phrases` of the language file), each as its
    /// lowercase words (`and their files`): for a choice with a default or of a destructive action,
    /// the only words that say the value in an order besides the value itself (`order::order`).
    pub phrases: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    TextList,
    Number {
        min: u64,
        max: u64,
    },
    NumberList {
        min: u64,
        max: u64,
    },
    /// A fixed list; a yes/no flag is a choice of `true` and `false`.
    Choice(Vec<Choice>),
    /// A set of `key=value` entries; `keys` are the keys ursine knows.
    Settings {
        keys: Vec<String>,
    },
    Json,
    /// `end`, `before <offset>` or `from <offset>`.
    Cursor,
}

/// How an argument is grounded: the position rule only applies to `Text` and `Number`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Text,
    Number,
    Choice,
    Other,
}

impl Kind {
    pub fn class(&self) -> Class {
        match self {
            Kind::Text | Kind::TextList => Class::Text,
            Kind::Number { .. } | Kind::NumberList { .. } => Class::Number,
            Kind::Choice(_) => Class::Choice,
            Kind::Settings { .. } | Kind::Json | Kind::Cursor => Class::Other,
        }
    }

    /// A choice whose values are `true` and `false`.
    pub fn is_flag(&self) -> bool {
        matches!(self, Kind::Choice(cs) if cs.iter().all(|c| c.value.is_boolean()))
    }
}

/// The validity decision of one parameter (data: `structure.json`, `"valid"`).
#[derive(Debug, Clone, PartialEq)]
pub enum Valid {
    /// The value must be a name the system lists (`list` of the argument).
    List,
    /// The value must have this shape (`crate::shape`).
    Shape(String),
    /// Free text: grounded by its span alone.
    Free,
    /// Checked by the type itself (a number range, a fixed list, a flag).
    Typed,
    /// Copies another argument.
    Derived,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgInfo {
    pub name: String,
    pub rust_type: String,
    pub required: bool,
    pub kind: Kind,
    pub secret: bool,
    pub not_secret: bool,
    /// How the value is checked besides being in the person's words: a system list, a shape, free
    /// text, or its own type (`None`: no decision, which a rule rejects).
    pub valid: Option<Valid>,
    /// Words that point at this argument: its usual spellings (secret arguments) or its position cues.
    pub cues: Vec<String>,
    /// What happens when the argument is not set (changing actions, optional arguments).
    pub default_effect: Option<String>,
    /// What a screen shows in the slot of this argument while it is still to be given, in plain
    /// words ("a user"): never the argument's name.
    pub noun: Option<String>,
    /// What a screen shows in the slot when the argument is optional and not given: what the
    /// action then does, in plain words ("every printer").
    pub unset: Option<String>,
    /// The words of the sentence just before the slot that `noun` and `unset` stand in for
    /// ("the printer" before the slot becomes "every printer").
    pub lead: Option<String>,
    /// `<read action>.<what>`: the read that lists the values of this argument.
    pub list: Option<String>,
    /// A list of one entry, the value this argument takes when the request says none (the default
    /// zone of the firewall); a value taken so is shown in a confirmation, never run unseen.
    pub default_list: Option<String>,
    /// A system list of the values seen now (`get_network.wifi`, the scanned Wi-Fi networks): when
    /// it is read, a request names the value only as one of its names; when it is not, the shape
    /// decides. Unlike `list`, a value outside it may still be typed at its question.
    pub known: Option<String>,
    /// A choice with a default that an order must still say, or it is asked, whether or not the model
    /// sent the default (`order::order`): its value says which object the change acts on (the
    /// installation of the user or of the system) or whether the change happens at all (a preview or
    /// the real run of a destructive change). Any other default the request does not say is the default.
    pub ask_unsaid: bool,
    /// The argument whose value this one copies (`confirm_device` copies `device`); it has no slot.
    pub derived_from: Option<String>,
    /// ursine refuses the call without this argument when the named argument has that value
    /// (`addresses` when `method` is `static`): it is then asked like a required one.
    pub required_when: BTreeMap<String, Value>,
    pub allow_empty: bool,
    /// The text has several lines; the guided form ends them with a line that holds one dot.
    pub multiline: bool,
    /// The text is one word: ursine refuses a search text with a space in it, so a text of several words is asked again
    /// before any call is made (`Form`, `ground_one`).
    pub one_word: bool,
    /// The question the guided form asks.
    pub ask: String,
    /// A value that deserializes, from the tool list.
    pub example: Value,
    /// The arguments of which a call names exactly one, this one among them (`uid`, `name`); empty
    /// for any other argument. The first is the one the guided form asks about.
    pub one_of: Vec<String>,
    /// The entries of the verb family that say no value of this choice (`turn`, `set`; `delete`
    /// for the files of a deleted user), from `neutral_verbs` of the language file: the data rule
    /// `verb_values` holds every family entry to one value's `verbs` or to this list.
    pub neutral_verbs: Vec<String>,
    /// The nouns of a choice (`files`, `home folder` for the files of a deleted user): every phrase
    /// of a value holds one (data rule `order_words`), so no phrase says a value without naming
    /// what it is about.
    pub nouns: Vec<String>,
    /// A choice of a change that is destructive, has a default value, is a yes or no flag, or has
    /// a cue word or value a text argument of the same action could hold (`create a user admin`:
    /// the name or the rights): a request says its value only in a phrase of that value, or by the
    /// value itself where no text argument could hold it, never in a loose cue word (`order`,
    /// `ground`). Computed once, when the catalog is read.
    pub phrased: bool,
    /// The value of this argument that widens a destructive action (deletes more, forces, reaches the whole system):
    /// only the person's own phrase for it grounds it, never a loose cue word and never the model's proposal
    /// (`widens` of `structure.json`; `ground_phrased`).
    pub widens: Option<Value>,
}

/// Could a text argument among `args` hold the word `w` as its value: a free text, or a shape that
/// accepts the word. Secret and copied arguments hold nothing a request says; an argument with a system
/// list holds only the names the list has, which the grammar checks when it reads them (`order`).
pub fn holds_text(args: &[ArgInfo], w: &str) -> bool {
    args.iter()
        .filter(|y| matches!(y.kind, Kind::Text | Kind::TextList) && !y.secret && y.derived_from.is_none())
        .any(|y| {
            y.list.is_none()
                && match &y.valid {
                    Some(Valid::Shape(s)) => crate::shape::ok(s, w),
                    Some(Valid::Free) | None => true,
                    Some(Valid::List | Valid::Typed | Valid::Derived) => false,
                }
        })
}

impl ArgInfo {
    /// The value of a choice that the action takes when the argument is not given: the one whose
    /// label is the argument's `unset` text (`and keep their files`): a choice with one is phrased.
    pub fn default_choice(&self) -> Option<&Choice> {
        let Kind::Choice(cs) = &self.kind else { return None };
        self.unset.as_ref().and_then(|u| cs.iter().find(|c| c.label == *u))
    }

    /// Required, or required because of a value these arguments hold (`required_when`).
    pub fn required_with(&self, args: &Args) -> bool {
        self.required
            || self
                .required_when
                .iter()
                .any(|(k, v)| args.get(k) == Some(v))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Text(String),
    Slot(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Consequence {
    /// Decided once by a person: there is nothing to add.
    None,
    Line(String),
    /// One line per value of a flag or fixed list; `None` is no line for that value; the key
    /// `Value::Null` is the line for "not set" of an optional argument.
    ByValue {
        arg: String,
        lines: Vec<(Value, Option<String>)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Readback {
    pub action: String,
    /// Argument of the read action to argument of the confirmed action.
    pub args: BTreeMap<String, String>,
    /// Argument of the confirmed action whose value (after the last `#`) picks the entries of the read that
    /// are shown: what a change named is shown, not the whole list it sits in.
    pub filter: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReadbackSpec {
    None,
    Read(Readback),
    /// A recipe whose only read-back is the exit status of the program: no read shows the new state.
    Status,
}

#[derive(Debug, Clone)]
pub struct ActionInfo {
    /// The action is a recipe (`data/recipes.json`): the runner runs it, never ursine.
    pub recipe: bool,
    pub module: String,
    pub name: String,
    pub description: String,
    pub destructive: bool,
    pub read_only: bool,
    /// Yes or no arguments of a read that make one call a change when true (`refresh` of
    /// `list_apk_updates`), from ursine's own marking per call. See [`ActionInfo::reads`].
    pub writes_when: Vec<String>,
    /// The field of the answer to a dry run of this action that names what a real run deletes
    /// besides its target (`would_delete` of `restore_snapshot`): shown before the confirmation.
    pub preview: Option<String>,
    pub sentence: String,
    pub segments: Vec<Segment>,
    /// Other sentences of the action, each used when its argument is in the call (`sentence_by`
    /// of the language file): a user named by number reads differently from one named by name.
    pub alt: Vec<(String, Vec<Segment>)>,
    pub args: Vec<ArgInfo>,
    /// `None` is "missing", which the rules reject for a changing action.
    pub consequence: Option<Consequence>,
    pub readback: Option<ReadbackSpec>,
    /// The verbs a person orders the action with (`verb_families` of the language file), in their
    /// base form, one word each (`reboot`, `delete`): the data rule `verb_families` holds them to
    /// lowercase letters and to the base form. A change is certain only when its request opens with
    /// one of them, or with a phrase of `verb_phrases` (`order::order`).
    pub verb_family: BTreeSet<String>,
    /// The phrasal verbs of the family (`power off`, `shut down`): a verb and its particle, the
    /// order only with that particle (`power up` is no power off).
    pub verb_phrases: Vec<(String, String)>,
    /// Every form of the verbs of the family and of its phrases (`reboots`, `rebooted`,
    /// `rebooting`, `built`): the words that say the operation in any tense, which a read gives way
    /// to and which no other part of a change's request may hold.
    pub verb_forms: BTreeSet<String>,
    /// Other nouns for the object of the action (`object_words` of the language file): `initramfs`
    /// for the boot image; a phrase of several words is matched whole (`a partition`). The grammar of a
    /// certain request places them in the object of an order or a look (`order`).
    pub object_words: BTreeSet<String>,
    /// When an order of the action may end with `now` (`order_ends`; `runs_now` of the language
    /// file): `None` never, else when every listed choice holds one of its listed values (`service_action`:
    /// start, stop or restart run at once, enable and disable set what happens at boot).
    pub runs_now: Option<BTreeMap<String, BTreeSet<String>>>,
    /// An argument name or `confirm_word`; destructive actions only.
    pub confirm_target: Option<String>,
    pub confirm_word: Option<String>,
    /// The states the answer of a read shows, per object they are said of (an object word of the
    /// read, a word of its module's name, or a system list of its own answer, whose entries they are
    /// about): each a word of `state_words` with the field of the answer that shows it (`bluetooth`:
    /// `on` is `adapter.powered`; `[]` steps into the entries of a list, `services[].state`; `states`
    /// of the language file). A question may end with one right after its object (`is bluetooth
    /// on?`, `order::look`).
    pub states: BTreeMap<String, BTreeMap<String, String>>,
    /// What an order of the change must name besides its verb (`order_objects` of the language
    /// file): `None` is its object words or the first argument of each sentence that is no choice
    /// the verb says; `Some([])` an action on the whole system that names nothing (`reboot`);
    /// `Some(args)` the value of one of these arguments (`upgrade_nix`: `all` or `package`).
    pub order_object: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub language: String,
    pub stopwords: BTreeSet<String>,
    /// Words that say a request means every one (`all`, `every`): a closed list of the language file.
    pub all_words: BTreeSet<String>,
    /// Words that open a question (`is`, `which`): a closed list of the language file.
    pub question_words: BTreeSet<String>,
    /// Verbs that ask to see something (`show`, `list`, `check`): a request that opens with one is a look,
    /// and a value of a choice in it (`show the wifi state, on or off`) sets nothing.
    pub look_words: BTreeSet<String>,
    /// Words of courtesy, articles and the pronouns of a request (`please`, `could`, `you`, `the`,
    /// `my`): a clause may open with them before the verb that orders a change (`choose::orders_change`).
    pub courtesy_words: BTreeSet<String>,
    /// Modal verbs (`can`, `could`, `would`, `will`): a clause may open with them before the verb that
    /// orders a change (`choose::orders_change`).
    pub modal_words: BTreeSet<String>,
    /// Words that make what follows an obligation (`should`, `must`, `need to`): a verb form after
    /// `be` after one of them orders the change (`all users should be deleted`).
    pub obligation_words: BTreeSet<String>,
    /// The openings of an order (`please`, `could you please`), each as its words: nothing else may
    /// stand before the verb of a certain change (`order::order`).
    pub order_openings: Vec<Vec<String>>,
    /// The determiners an order may hold before its object (`the`, `my`).
    pub determiners: BTreeSet<String>,
    /// Words an order may end with that say only when it runs (`now`): never in an order that takes
    /// a free text, which could hold the word.
    pub order_ends: BTreeSet<String>,
    /// The words that open a look (`what`, `show`, `tell me`), each as its words (`order::look`).
    pub look_openings: Vec<Vec<String>>,
    /// The other words a look may hold besides its objects (`the`, `of`).
    pub look_glue: BTreeSet<String>,
    /// The words a look may put right before its object, after at most a determiner (`all`, `any`:
    /// `do i have any printers`), and nowhere else.
    pub look_quantifiers: BTreeSet<String>,
    /// The words of a state a read may report (`on`, `running`): the closed list the `states` of
    /// each read are taken from.
    pub state_words: BTreeSet<String>,
    /// The first words that make a request a question about a state without a question mark (`is`,
    /// `are`): a state word stands only in such a question, or in one that opens with a word of
    /// `question_words` and ends with `?`.
    pub state_question_openings: BTreeSet<String>,
    /// Particles that make a phrasal verb of the action's verb (`bring up`, `shut down`, `back up`): the
    /// second word of every phrase of a verb family.
    pub particle_words: BTreeSet<String>,
    /// The words that negate the verb right after them (`don't`, `not`, `never`): a negated change that takes a
    /// secret opens no hidden prompt (`secret::redact`).
    pub negation_words: BTreeSet<String>,
    /// The whole lines that ask what the assistant can do (`help`, `what can you do`), lowercase, without a closing `?` or `.`.
    pub help_phrases: BTreeSet<String>,
    /// The filler words that take an object of their own (`use`, `need`, `make`): a verb right after one is no verb of
    /// the order unless `to` comes between (`use backup for bob`, `i need to reboot`; `secret::frame_line`).
    pub object_filler_words: BTreeSet<String>,
    /// Words of time and condition (`tomorrow`, `unless`, `instead`; `time_and_condition_words` of the
    /// language file): no content, kept by the redaction where a grammar word is (`secret::Vocabulary`).
    pub time_words: BTreeSet<String>,
    /// Forms of be, have and do (`has`, `did`): a clause that opens with one states or asks, it
    /// does not order (`i have forgotten which tools`).
    pub auxiliary_words: BTreeSet<String>,
    /// Prepositions (`with`, `on`, `to`): in a look (`order::look`), one of its glue words only before
    /// an object of the read (`on /dev/sda`); anywhere else it is a particle (`bluetooth on`).
    pub preposition_words: BTreeSet<String>,
    /// Units of a size, one set per kind (`MiB`, `mebibytes`, `mb`): a unit after a number value is
    /// part of the value only when the argument that carries the number is named by a unit of the same
    /// set (`start_mib`), never for an index, a count or an identifier.
    pub unit_families: Vec<BTreeSet<String>>,
    /// Function words of an ordinary request (`could`, `want`, `just`): they name no object.
    pub filler_words: BTreeSet<String>,
    /// The words that join a second clause to a request (`and`, `then`; `joining_words` of the
    /// language file): a text value that may hold white space holds none (`order::order`).
    pub joining_words: BTreeSet<String>,
    /// The verbs of every change family, one word each: a single-word entry, or the verb of a
    /// phrase (`open`, `snapshot`, `power`). A read never takes one as an object outside a look
    /// that opens with one of its own openings (`order::look`).
    pub change_verbs: BTreeSet<String>,
    /// Every form of the verbs of every change family (`reboots`, `deleted`): a text value that may
    /// hold white space holds none (`order::order`).
    pub change_forms: BTreeSet<String>,
    pub module_labels: BTreeMap<String, String>,
    /// The capability answer's groups in everyday words (`help_groups` of the language file), in the order they are
    /// shown. Every module of the tool list is in exactly one (`tests/capability_answer.rs`).
    pub help_groups: Vec<HelpGroup>,
    /// The forms of a verb that no rule of the language makes (`irregular_verbs` of the language
    /// file): base form to forms (`build`: `built`).
    pub irregular_verbs: BTreeMap<String, Vec<String>>,
    /// Base forms of verbs that end as a regular past, participle or third person does (`shred`,
    /// `ping`, `mkfs`; `suffixed_base_forms` of the language file): `rules::base_form` takes them.
    pub suffixed_base_forms: BTreeSet<String>,
    /// Every sentence and word of the screens that is not an action's own.
    pub ui: BTreeMap<String, String>,
    pub(crate) actions: Vec<ActionInfo>,
    pub(crate) recipes: BTreeMap<String, crate::recipe::Recipe>,
    pub(crate) modules: Vec<String>,
    /// Skeleton to action and sentence (0 is `segments`, n is `alt[n - 1]`); `None` when two
    /// sentences share the skeleton, which the skeletons rule reports.
    pub(crate) skeletons: HashMap<String, Option<(usize, usize)>>,
    /// Where the names of each system list come from (`list_sources` of `structure.json`).
    pub list_sources: BTreeMap<String, ListSource>,
}

const TOOLS: &str = include_str!("../../../data/tools.json");
const STRUCTURE: &str = include_str!("../../../data/templates/structure.json");
const ENGLISH: &str = include_str!("../../../data/templates/en.json");

#[derive(Deserialize)]
struct StructureFile {
    actions: BTreeMap<String, StructAction>,
    #[serde(default)]
    list_sources: BTreeMap<String, ListSource>,
}

/// Where the names of a system list come from (`list_sources` of `structure.json`; every list
/// declares it, data rule `list_sources`). `trusted`: the system's own lists (saved connections,
/// paired devices, users, installed packages). `broadcast`: names another device controls (the
/// scanned Wi-Fi networks, the nearby Bluetooth devices); an entry the list `trusted` also holds by
/// the same name is trusted, and `details` are lists that map a name to what tells two entries
/// apart. `detail`: such a list, never the list of a value.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ListSource {
    pub source: String,
    pub trusted: Option<String>,
    #[serde(default)]
    pub details: Vec<String>,
    /// The language file's words for an entry the trusted list holds or not: `entry_trusted_{label}`
    /// and `entry_broadcast_{label}` of its `ui`.
    pub label: Option<String>,
}

impl ListSource {
    pub fn broadcast(&self) -> bool {
        self.source == "broadcast"
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StructAction {
    #[serde(default)]
    args: BTreeMap<String, StructArg>,
    confirm_target: Option<String>,
    readback: Option<Value>,
    preview: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct StructArg {
    list: Option<String>,
    default_list: Option<String>,
    known: Option<String>,
    #[serde(default)]
    ask_unsaid: bool,
    widens: Option<Value>,
    #[serde(default)]
    secret: bool,
    #[serde(default)]
    not_secret: bool,
    valid: Option<String>,
    choices: Option<Vec<String>>,
    min: Option<u64>,
    max: Option<u64>,
    derived_from: Option<String>,
    #[serde(default)]
    required_when: BTreeMap<String, Value>,
    #[serde(default)]
    allow_empty: bool,
    #[serde(default)]
    multiline: bool,
    #[serde(default)]
    one_word: bool,
}

/// One group of the capability answer: a heading in everyday words, the ursine modules it covers, the words a
/// follow-up question names it by, and two example requests a person would type.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct HelpGroup {
    pub heading: String,
    pub modules: Vec<String>,
    pub topics: Vec<String>,
    pub examples: Vec<String>,
}

#[derive(Deserialize)]
struct LangFile {
    language: String,
    #[serde(default)]
    stopwords: Vec<String>,
    #[serde(default)]
    all_words: Vec<String>,
    #[serde(default)]
    question_words: Vec<String>,
    #[serde(default)]
    look_words: Vec<String>,
    #[serde(default)]
    courtesy_words: Vec<String>,
    #[serde(default)]
    modal_words: Vec<String>,
    #[serde(default)]
    obligation_words: Vec<String>,
    #[serde(default)]
    particle_words: Vec<String>,
    #[serde(default)]
    negation_words: Vec<String>,
    #[serde(default)]
    help_phrases: Vec<String>,
    #[serde(default)]
    object_filler_words: Vec<String>,
    #[serde(default)]
    time_and_condition_words: Vec<String>,
    #[serde(default)]
    auxiliary_words: Vec<String>,
    #[serde(default)]
    preposition_words: Vec<String>,
    #[serde(default)]
    unit_families: Vec<Vec<String>>,
    #[serde(default)]
    filler_words: Vec<String>,
    #[serde(default)]
    order_openings: Vec<String>,
    #[serde(default)]
    determiners: Vec<String>,
    #[serde(default)]
    order_ends: Vec<String>,
    #[serde(default)]
    look_openings: Vec<String>,
    #[serde(default)]
    look_glue: Vec<String>,
    #[serde(default)]
    state_words: Vec<String>,
    #[serde(default)]
    state_question_openings: Vec<String>,
    #[serde(default)]
    verb_families: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    object_words: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    runs_now: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    order_objects: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    look_quantifiers: Vec<String>,
    #[serde(default)]
    joining_words: Vec<String>,
    #[serde(default)]
    irregular_verbs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    suffixed_base_forms: Vec<String>,
    #[serde(default)]
    modules: BTreeMap<String, String>,
    #[serde(default)]
    help_groups: Vec<HelpGroup>,
    #[serde(default)]
    ui: BTreeMap<String, String>,
    #[serde(default)]
    actions: BTreeMap<String, LangAction>,
}

#[derive(Deserialize, Default)]
struct LangAction {
    #[serde(default)]
    sentence: String,
    #[serde(default)]
    sentence_by: BTreeMap<String, String>,
    consequence: Option<Value>,
    confirm_word: Option<String>,
    #[serde(default)]
    args: BTreeMap<String, LangArg>,
    #[serde(default)]
    states: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Deserialize, Default)]
struct LangArg {
    #[serde(default)]
    ask: String,
    #[serde(default)]
    cues: Vec<String>,
    default_effect: Option<String>,
    noun: Option<String>,
    unset: Option<String>,
    lead: Option<String>,
    #[serde(default)]
    values: BTreeMap<String, LangValue>,
    #[serde(default)]
    neutral_verbs: Vec<String>,
    #[serde(default)]
    nouns: Vec<String>,
}

#[derive(Deserialize, Default)]
struct LangValue {
    label: Option<String>,
    #[serde(default)]
    cues: Vec<String>,
    #[serde(default)]
    verbs: Vec<String>,
    #[serde(default)]
    phrases: Vec<String>,
}

/// A data file read as `T`, refused when any map of it, at any level, holds a key twice: JSON
/// keeps the last one without a word (`set_hostname` twice in `object_words` lost `machine`).
pub fn read_data<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    struct Once;
    impl<'de> Deserialize<'de> for Once {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Once, D::Error> {
            d.deserialize_any(Once)
        }
    }
    impl<'de> serde::de::Visitor<'de> for Once {
        type Value = Once;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("JSON with each key of a map once")
        }
        fn visit_bool<E>(self, _: bool) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_str<E>(self, _: &str) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_unit<E>(self) -> Result<Once, E> {
            Ok(Once)
        }
        fn visit_seq<S: serde::de::SeqAccess<'de>>(self, mut q: S) -> Result<Once, S::Error> {
            while q.next_element::<Once>()?.is_some() {}
            Ok(Once)
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, mut m: M) -> Result<Once, M::Error> {
            let mut seen = BTreeSet::new();
            while let Some(k) = m.next_key::<String>()? {
                if !seen.insert(k.clone()) {
                    return Err(serde::de::Error::custom(format!("the key {k:?} is written twice")));
                }
                m.next_value::<Once>()?;
            }
            Ok(Once)
        }
    }
    serde_json::from_str::<Once>(text).map_err(|e| e.to_string())?;
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// The key under which a choice value is written in the data files: strings as they are,
/// everything else (`true`, `false`) as its JSON text.
pub fn value_key(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The forms of an English verb in its base form: the base, the third person, the past and the
/// participle (`delete`, `deletes`, `deleted`, `deleting`; `drop`, `dropped`; `empty`, `emptied`),
/// and the forms `irregular` gives (`build`: `built`). A spelling rule that does not apply makes a
/// word nobody types (`opend`), which is harmless.
pub fn verb_forms(base: &str, irregular: &BTreeMap<String, Vec<String>>) -> BTreeSet<String> {
    let vowel = |c: char| "aeiou".contains(c);
    let cs: Vec<char> = base.chars().collect();
    let (last, prev) = (cs.last().copied().unwrap_or(' '), cs.iter().rev().nth(1).copied().unwrap_or(' '));
    let stem: String = cs.iter().take(cs.len().saturating_sub(1)).collect();
    let consonant_y = last == 'y' && !vowel(prev);
    let mut out: BTreeSet<String> = [base.to_string()].into();
    if ["s", "x", "z", "ch", "sh", "o"].iter().any(|e| base.ends_with(e)) {
        out.insert(format!("{base}es"));
    } else if consonant_y {
        out.insert(format!("{stem}ies"));
    } else {
        out.insert(format!("{base}s"));
    }
    if last == 'e' {
        out.insert(format!("{base}d"));
        out.insert(if base.ends_with("ee") { format!("{base}ing") } else { format!("{stem}ing") });
    } else {
        out.insert(if consonant_y { format!("{stem}ied") } else { format!("{base}ed") });
        out.insert(format!("{base}ing"));
        // a final consonant after a vowel may double (`dropped`, `cancelled`)
        if !vowel(last) && !"wxy".contains(last) && vowel(prev) {
            out.insert(format!("{base}{last}ed"));
            out.insert(format!("{base}{last}ing"));
        }
    }
    out.extend(irregular.get(base).into_iter().flatten().cloned());
    out
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn segments(sentence: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = sentence;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let name = &rest[open + 1..open + close];
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            text.push_str(&rest[..open + close + 1]);
            rest = &rest[open + close + 1..];
            continue;
        }
        text.push_str(&rest[..open]);
        if !text.is_empty() {
            out.push(Segment::Text(std::mem::take(&mut text)));
        }
        out.push(Segment::Slot(name.to_string()));
        rest = &rest[open + close + 1..];
    }
    text.push_str(rest);
    if !text.is_empty() {
        out.push(Segment::Text(text));
    }
    out
}

fn consequence(spec: &Value, args: &[ArgInfo]) -> Result<Consequence, String> {
    match spec {
        Value::String(s) if s == "none" => Ok(Consequence::None),
        Value::String(s) => Ok(Consequence::Line(s.clone())),
        Value::Object(o) => {
            let arg = o
                .get("by")
                .and_then(Value::as_str)
                .ok_or("consequence: no `by`")?
                .to_string();
            let lines = o
                .get("lines")
                .and_then(Value::as_object)
                .ok_or("consequence: no `lines`")?;
            let info = args.iter().find(|a| a.name == arg);
            let mut out = Vec::new();
            for (k, v) in lines {
                let text = v
                    .as_str()
                    .ok_or_else(|| format!("consequence line {k} is not text"))?;
                let line = if text == "none" {
                    None
                } else {
                    Some(text.to_string())
                };
                let key = if k == "unset" {
                    Value::Null
                } else if let Some(Kind::Choice(cs)) = info.map(|a| &a.kind) {
                    cs.iter()
                        .find(|c| value_key(&c.value) == *k)
                        .map_or_else(|| Value::String(k.clone()), |c| c.value.clone())
                } else {
                    Value::String(k.clone())
                };
                out.push((key, line));
            }
            Ok(Consequence::ByValue { arg, lines: out })
        }
        _ => Err("consequence is neither text nor an object".into()),
    }
}

fn readback(spec: &Value) -> Result<ReadbackSpec, String> {
    match spec {
        Value::String(s) if s == "none" => Ok(ReadbackSpec::None),
        Value::Object(o) => {
            let action = o
                .get("action")
                .and_then(Value::as_str)
                .ok_or("readback: no `action`")?
                .to_string();
            let mut args = BTreeMap::new();
            if let Some(m) = o.get("args").and_then(Value::as_object) {
                for (k, v) in m {
                    args.insert(
                        k.clone(),
                        v.as_str()
                            .ok_or("readback: argument names are text")?
                            .to_string(),
                    );
                }
            }
            let filter = match o.get("filter") {
                None => None,
                Some(f) => Some(f.as_str().ok_or("readback: `filter` names an argument")?.to_string()),
            };
            Ok(ReadbackSpec::Read(Readback { action, args, filter }))
        }
        _ => Err("readback is neither `none` nor an object".into()),
    }
}

fn kind_of(
    p: &toolgen::Param,
    s: &StructArg,
    lang: &LangArg,
    labels: &BTreeMap<String, String>,
    stop: &BTreeSet<String>,
) -> Result<Kind, String> {
    let choice_values: Option<Vec<Value>> = if let Some(c) = &s.choices {
        Some(c.iter().map(|x| json!(x)).collect())
    } else {
        match p.ty.as_str() {
            "ModuleId" | "TriState" | "NixRepoSource" | "ServiceOp" | "BluetoothOp" => Some(
                p.schema
                    .get("enum")
                    .and_then(Value::as_array)
                    .ok_or("enum type without enum schema")?
                    .clone(),
            ),
            "bool" | "Option<bool>" => Some(vec![json!(true), json!(false)]),
            _ => None,
        }
    };
    if let Some(values) = choice_values {
        let choices = values
            .into_iter()
            .map(|v| {
                let key = value_key(&v);
                let l = lang.values.get(&key);
                let label = l.and_then(|l| l.label.clone()).unwrap_or_else(|| {
                    if p.ty == "ModuleId" {
                        labels.get(&key).cloned().unwrap_or_else(|| key.clone())
                    } else if v.is_boolean() {
                        if v == json!(true) {
                            "yes".into()
                        } else {
                            "no".into()
                        }
                    } else {
                        key.clone()
                    }
                });
                let mut cues: Vec<String> = Vec::new();
                // a flag is selected by its listed cue words only; a fixed-list value also by the words of its name
                let name_words = if v.is_boolean() {
                    Vec::new()
                } else {
                    words(&label)
                };
                // the stopword filter drops words of the label only: a cue the language file lists is kept ("on")
                let listed = l
                    .map(|l| l.cues.iter().flat_map(|c| words(c)).collect::<Vec<_>>())
                    .unwrap_or_default();
                for w in listed
                    .into_iter()
                    .chain(name_words.into_iter().filter(|w| !stop.contains(w)))
                {
                    if !cues.contains(&w) {
                        cues.push(w);
                    }
                }
                Choice {
                    value: v,
                    label,
                    cues,
                    verbs: l.map(|l| l.verbs.clone()).unwrap_or_default(),
                    phrases: l.map(|l| l.phrases.iter().map(|p| p.split_whitespace().map(str::to_string).collect()).collect()).unwrap_or_default(),
                }
            })
            .collect();
        return Ok(Kind::Choice(choices));
    }
    let (tmin, tmax) = match p.ty.as_str() {
        "u64" => (0, u64::MAX),
        _ => (0, u64::from(u32::MAX)),
    };
    let (min, max) = (s.min.unwrap_or(tmin), s.max.unwrap_or(tmax));
    Ok(match p.ty.as_str() {
        "String" | "Option<String>" => Kind::Text,
        "Vec<String>" => Kind::TextList,
        "u32" | "u64" | "Option<u32>" => Kind::Number { min, max },
        "Option<Vec<u32>>" => Kind::NumberList { min, max },
        "Box<BtrbkSettings>" | "Box<BoosterConfigPatch>" => Kind::Settings {
            keys: p
                .schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .ok_or("settings type without properties")?,
        },
        "serde_json::Value" => Kind::Json,
        "LogCursor" => Kind::Cursor,
        other => return Err(format!("no kind for the type {other}")),
    })
}

impl ActionInfo {
    /// The request holds a form of a verb of the action's family: whole words, lowercased, cut at
    /// every character that is not a letter or a digit (the cut of `words`), no stop list. `lines`
    /// are all the redacted lines of the request.
    pub fn verb_in<S: AsRef<str>>(&self, lines: &[S]) -> bool {
        lines
            .iter()
            .flat_map(|l| words(l.as_ref()))
            .any(|w| self.verb_forms.contains(&w))
    }
}

impl Catalog {
    /// The data files compiled into the program.
    pub fn builtin() -> Result<Catalog, Vec<String>> {
        Catalog::from_parts(TOOLS, &crate::recipe::shipped(), STRUCTURE, ENGLISH)
    }

    /// From the text of the three files. An error means a file is not readable data; whether the
    /// data satisfies the contract is for `rules`.
    pub fn from_json(tools: &str, structure: &str, language: &str) -> Result<Catalog, Vec<String>> {
        Catalog::from_parts(tools, &[], structure, language)
    }

    /// From the text of ursine's tool list, the loaded recipes, and the text of the structure and language files.
    /// Each recipe becomes one more action, after ursine's, whose structure the recipe derives itself.
    pub fn from_parts(tools: &str, recipes: &[crate::recipe::Recipe], structure: &str, language: &str) -> Result<Catalog, Vec<String>> {
        let mut tools: Vec<toolgen::Tool> =
            read_data(tools).map_err(|e| vec![format!("tools.json: {e}")])?;
        tools.extend(crate::recipe::tools(recipes));
        let mut structure: StructureFile =
            read_data(structure).map_err(|e| vec![format!("structure.json: {e}")])?;
        let lang: LangFile =
            read_data(language).map_err(|e| vec![format!("language file: {e}")])?;
        let mut errors = Vec::new();
        for name in structure.actions.keys().filter(|n| recipes.iter().any(|r| &r.name == *n)) {
            errors.push(format!("structure.json: {name} is a recipe, which derives its own structure"));
        }
        let runs_now: BTreeSet<&String> = lang.runs_now.keys().collect();
        for (field, names) in [
            ("verb_families", lang.verb_families.keys().collect::<BTreeSet<_>>()),
            ("object_words", lang.object_words.keys().collect()),
            ("runs_now", runs_now),
            ("order_objects", lang.order_objects.keys().collect()),
        ] {
            for name in names.into_iter().filter(|n| !tools.iter().any(|t| &t.action == *n)) {
                errors.push(format!("{field}: {name} is no action of the tool list"));
            }
        }
        for name in structure.actions.keys().chain(lang.actions.keys()) {
            if !tools.iter().any(|t| &t.action == name) {
                errors.push(format!("{name} is no action of the tool list"));
            }
        }
        errors.extend(check_recipes(recipes, &lang));
        for r in recipes {
            structure.actions.insert(r.name.clone(), recipe_structure(r));
        }
        // the grammar folds only ASCII and compares the words of the data with the request folded:
        // a cue, object word, phrase or noun is written in lowercase ASCII, or it would match nothing
        let lower = |w: &str| w.is_ascii() && !w.chars().any(|c| c.is_ascii_uppercase());
        let mut words_of: Vec<(String, &String)> = lang
            .object_words
            .iter()
            .flat_map(|(a, ws)| ws.iter().map(move |w| (format!("{a}: the object word"), w)))
            .collect();
        for (a, la) in &lang.actions {
            for (n, x) in &la.args {
                let at = format!("{a}.{n}");
                // a cue word says one value: listed under two values of one argument it says neither,
                // and the file is refused (`daemon`: the services or the ursine daemon)
                let mut of: BTreeMap<String, &String> = BTreeMap::new();
                for (k, v) in &x.values {
                    for w in &v.cues {
                        if let Some(first) = of.insert(w.to_lowercase(), k).filter(|first| *first != k) {
                            errors.push(format!("{at}: the cue word {w:?} is listed under the values {first} and {k}"));
                        }
                    }
                }
                words_of.extend(x.cues.iter().chain(&x.nouns).map(|w| (format!("{at}: the cue word or noun"), w)));
                for v in x.values.values() {
                    words_of.extend(v.cues.iter().map(|w| (format!("{at}: the cue word"), w)));
                    words_of.extend(v.phrases.iter().map(|w| (format!("{at}: the phrase"), w)));
                }
            }
        }
        for (at, w) in words_of.into_iter().filter(|(_, w)| !lower(w)) {
            errors.push(format!("{at} {w:?} is not lowercase ASCII"));
        }
        let stopwords: BTreeSet<String> = lang.stopwords.iter().map(|w| w.to_lowercase()).collect();
        let mut actions = Vec::new();
        let mut modules: Vec<String> = Vec::new();
        for t in &tools {
            if !modules.contains(&t.module) {
                modules.push(t.module.clone());
            }
            let s = structure.actions.get(&t.action);
            let l = lang.actions.get(&t.action);
            let family: Vec<String> = lang.verb_families.get(&t.action).cloned().unwrap_or_default();
            let mut args = Vec::new();
            for p in &t.params {
                let sa = s.and_then(|s| s.args.get(&p.name));
                let la = l.and_then(|l| l.args.get(&p.name));
                let (default_s, default_l) = (StructArg::default(), LangArg::default());
                let (sa, la) = (sa.unwrap_or(&default_s), la.unwrap_or(&default_l));
                let kind = match kind_of(p, sa, la, &lang.modules, &stopwords) {
                    Ok(k) => k,
                    Err(e) => {
                        errors.push(format!("{}.{}: {e}", t.action, p.name));
                        Kind::Text
                    }
                };
                args.push(ArgInfo {
                    name: p.name.clone(),
                    rust_type: p.ty.clone(),
                    required: p.required,
                    kind,
                    secret: sa.secret,
                    not_secret: sa.not_secret,
                    valid: sa.valid.as_deref().map(|v| match v {
                        "list" => Valid::List,
                        "free" => Valid::Free,
                        "typed" => Valid::Typed,
                        "derived" => Valid::Derived,
                        other => {
                            Valid::Shape(other.strip_prefix("shape:").unwrap_or(other).to_string())
                        }
                    }),
                    cues: la
                        .cues
                        .iter()
                        .flat_map(|c| words(c))
                        .fold(Vec::new(), |mut v, w| {
                            if !v.contains(&w) {
                                v.push(w);
                            }
                            v
                        }),
                    default_effect: la.default_effect.clone(),
                    noun: la.noun.clone(),
                    unset: la.unset.clone(),
                    lead: la.lead.clone(),
                    list: sa.list.clone(),
                    default_list: sa.default_list.clone(),
                    known: sa.known.clone(),
                    ask_unsaid: sa.ask_unsaid,
                    widens: sa.widens.clone(),
                    derived_from: sa.derived_from.clone(),
                    required_when: sa.required_when.clone(),
                    allow_empty: sa.allow_empty,
                    multiline: sa.multiline,
                    one_word: sa.one_word,
                    ask: la.ask.clone(),
                    example: p.example.clone(),
                    one_of: if t.exactly_one.contains(&p.name) {
                        t.exactly_one.clone()
                    } else {
                        Vec::new()
                    },
                    neutral_verbs: la.neutral_verbs.clone(),
                    nouns: la.nouns.clone(),
                    phrased: false,
                });
            }
            // the one source of a phrased choice (`ArgInfo::phrased`)
            let phrased: Vec<bool> = args
                .iter()
                .map(|arg| {
                    let Kind::Choice(cs) = &arg.kind else { return false };
                    let text = cs
                        .iter()
                        .flat_map(|c| c.cues.iter().cloned().chain(c.value.as_str().map(str::to_lowercase)))
                        .any(|w| holds_text(&args, &w));
                    !t.read_only
                        && (t.destructive
                            || destructive_additions().contains(&t.action)
                            || arg.default_choice().is_some()
                            || arg.kind.is_flag()
                            || text)
                })
                .collect();
            for (arg, p) in args.iter_mut().zip(phrased) {
                arg.phrased = p;
            }
            let sentence = l.map(|l| l.sentence.clone()).unwrap_or_default();
            let mut info = ActionInfo {
                recipe: t.recipe,
                module: t.module.clone(),
                name: t.action.clone(),
                description: t.description.clone(),
                destructive: t.destructive || destructive_additions().contains(&t.action),
                read_only: t.read_only,
                writes_when: t.writes_when.clone(),
                preview: s.and_then(|s| s.preview.clone()),
                segments: segments(&sentence),
                alt: l
                    .map(|l| {
                        l.sentence_by
                            .iter()
                            .map(|(k, v)| (k.clone(), segments(v)))
                            .collect()
                    })
                    .unwrap_or_default(),
                sentence,
                args,
                consequence: None,
                readback: None,
                verb_family: family
                    .iter()
                    .filter(|w| !w.contains(' '))
                    .cloned()
                    .collect(),
                verb_phrases: family
                    .iter()
                    .filter_map(|w| w.split_once(' '))
                    .map(|(v, p)| (v.to_string(), p.to_string()))
                    .collect(),
                verb_forms: family
                    .iter()
                    .flat_map(|w| verb_forms(w.split(' ').next().unwrap_or(""), &lang.irregular_verbs))
                    .collect(),
                object_words: lang
                    .object_words
                    .get(&t.action)
                    .map(|f| f.iter().map(|w| w.to_lowercase()).collect())
                    .unwrap_or_default(),
                runs_now: lang
                    .runs_now
                    .get(&t.action)
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.iter().cloned().collect())).collect()),
                confirm_target: s.and_then(|s| s.confirm_target.clone()),
                confirm_word: l.and_then(|l| l.confirm_word.clone()),
                states: l.map(|l| l.states.clone()).unwrap_or_default(),
                order_object: lang.order_objects.get(&t.action).cloned(),
            };
            if let Some(c) = l.and_then(|l| l.consequence.as_ref()) {
                match consequence(c, &info.args) {
                    Ok(c) => info.consequence = Some(c),
                    Err(e) => errors.push(format!("{}: {e}", t.action)),
                }
            }
            if let Some(r) = s.and_then(|s| s.readback.as_ref()) {
                match readback(r) {
                    Ok(r) => info.readback = Some(r),
                    Err(e) => errors.push(format!("{}: {e}", t.action)),
                }
            }
            if let Some(r) = recipes.iter().find(|r| r.name == t.action).filter(|r| r.changes) {
                info.readback = Some(match &r.readback {
                    crate::recipe::Readback::Status => ReadbackSpec::Status,
                    crate::recipe::Readback::Read { read, args } => ReadbackSpec::Read(Readback {
                        action: read.clone(),
                        args: args.clone(),
                        filter: None,
                    }),
                });
            }
            actions.push(info);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut cat = Catalog {
            language: lang.language,
            stopwords,
            all_words: lang.all_words.iter().map(|w| w.to_lowercase()).collect(),
            question_words: lang.question_words.iter().map(|w| w.to_lowercase()).collect(),
            look_words: lang.look_words.iter().map(|w| w.to_lowercase()).collect(),
            courtesy_words: lang.courtesy_words.iter().map(|w| w.to_lowercase()).collect(),
            modal_words: lang.modal_words.iter().map(|w| w.to_lowercase()).collect(),
            obligation_words: lang.obligation_words.iter().map(|w| w.to_lowercase()).collect(),
            particle_words: lang.particle_words.iter().map(|w| w.to_lowercase()).collect(),
            negation_words: lang.negation_words.iter().map(|w| w.to_lowercase()).collect(),
            help_phrases: lang.help_phrases.iter().map(|w| w.to_lowercase()).collect(),
            object_filler_words: lang.object_filler_words.iter().map(|w| w.to_lowercase()).collect(),
            time_words: lang.time_and_condition_words.iter().map(|w| w.to_lowercase()).collect(),
            auxiliary_words: lang.auxiliary_words.iter().map(|w| w.to_lowercase()).collect(),
            unit_families: lang
                .unit_families
                .iter()
                .map(|f| f.iter().map(|w| w.to_lowercase()).collect())
                .collect(),
            preposition_words: lang
                .preposition_words
                .iter()
                .map(|w| w.to_lowercase())
                .collect(),
            order_openings: lang.order_openings.iter().map(|w| w.split_whitespace().map(str::to_lowercase).collect()).collect(),
            determiners: lang.determiners.iter().map(|w| w.to_lowercase()).collect(),
            order_ends: lang.order_ends.iter().map(|w| w.to_lowercase()).collect(),
            look_openings: lang.look_openings.iter().map(|w| w.split_whitespace().map(str::to_lowercase).collect()).collect(),
            look_glue: lang.look_glue.iter().map(|w| w.to_lowercase()).collect(),
            look_quantifiers: lang.look_quantifiers.iter().map(|w| w.to_lowercase()).collect(),
            state_words: lang.state_words.iter().map(|w| w.to_lowercase()).collect(),
            state_question_openings: lang.state_question_openings.iter().map(|w| w.to_lowercase()).collect(),
            filler_words: lang
                .filler_words
                .iter()
                .map(|w| w.to_lowercase())
                .collect(),
            joining_words: lang.joining_words.iter().map(|w| w.to_lowercase()).collect(),
            change_verbs: BTreeSet::new(),
            change_forms: BTreeSet::new(),
            module_labels: lang.modules,
            help_groups: lang.help_groups,
            irregular_verbs: lang.irregular_verbs,
            suffixed_base_forms: lang.suffixed_base_forms.iter().map(|w| w.to_lowercase()).collect(),
            ui: lang.ui,
            actions,
            recipes: recipes.iter().map(|r| (r.name.clone(), r.clone())).collect(),
            modules,
            skeletons: HashMap::new(),
            list_sources: structure.list_sources,
        };
        let mut index: HashMap<String, Option<(usize, usize)>> = HashMap::new();
        for (i, a) in cat.actions.iter().enumerate() {
            let sentences = std::iter::once(&a.segments).chain(a.alt.iter().map(|(_, s)| s));
            for (n, segs) in sentences.enumerate() {
                // a shared skeleton parses back to no sentence, never to whichever one came last
                index
                    .entry(skeleton_of(segs))
                    .and_modify(|e| *e = None)
                    .or_insert(Some((i, n)));
            }
        }
        cat.skeletons = index;
        let changes = cat.actions.iter().filter(|a| !a.read_only);
        cat.change_verbs = changes.clone().flat_map(|a| a.verb_family.iter().chain(a.verb_phrases.iter().map(|(v, _)| v)).cloned()).collect();
        cat.change_forms = changes.flat_map(|a| a.verb_forms.iter().cloned()).collect();
        Ok(cat)
    }

    pub fn actions(&self) -> &[ActionInfo] {
        &self.actions
    }

    /// The forms of a verb of this language ([`verb_forms`] with the language's irregular forms).
    pub fn forms_of(&self, base: &str) -> BTreeSet<String> {
        verb_forms(base, &self.irregular_verbs)
    }

    pub fn action(&self, name: &str) -> Option<&ActionInfo> {
        self.actions.iter().find(|a| a.name == name)
    }

    /// The recipe of this action name, when the action is one.
    pub fn recipe(&self, name: &str) -> Option<&crate::recipe::Recipe> {
        self.recipes.get(name)
    }

    /// Module names in tool-list order.
    pub fn modules(&self) -> &[String] {
        &self.modules
    }

    /// A sentence of the language file, its `{name}` places filled.
    pub fn say(&self, key: &str, fill: &[(&str, &str)]) -> String {
        let t = self
            .ui
            .get(key)
            .cloned()
            .unwrap_or_else(|| format!("[missing text: {key}]"));
        fill_places(&t, fill)
    }

    /// Every system list key some argument names (`list_users.users`), and the lists that
    /// show a change would do nothing (`NO_EFFECT`).
    pub fn list_keys(&self) -> BTreeSet<String> {
        self.actions
            .iter()
            .flat_map(|a| a.args.iter().flat_map(|x| [&x.list, &x.default_list, &x.known]))
            .flatten()
            .cloned()
            .chain(NO_EFFECT.iter().map(|r| r.list.to_string()))
            .collect()
    }

    /// Is the entry `name` of the list `key` one the system itself named: an entry of a trusted
    /// list, or of a broadcast list that its trusted list holds by the same name (a nearby device
    /// already paired, by its address). A list no source declares is broadcast (data rule
    /// `list_sources` refuses such a file).
    ///
    /// shortcut: the scanned Wi-Fi networks have no trusted list, so every one is broadcast, a network
    /// the computer has joined before too: a saved connection's name is a profile name, not the name
    /// of the network it joins, and ursine reports no such name (entry 52 of ursine's `ISSUES.md`);
    /// upgrade when ursine reports it: give `get_network.wifi` that list as its trusted list.
    pub fn entry_trusted(&self, key: &str, name: &str, lists: &dyn crate::lists::SystemLists) -> bool {
        match self.list_sources.get(key) {
            Some(s) if s.source == "trusted" => true,
            // a name of the trusted list, or a name of this list whose entry has the value of a trusted entry
            // (a paired device by the name it gives itself: `socket::SOURCES`)
            Some(s) if s.broadcast() => s.trusted.as_deref().and_then(|t| lists.entries(t)).is_some_and(|es| {
                es.iter().any(|e| e.name == name)
                    || lists.entries(key).unwrap_or_default().iter().any(|m| m.name == name && es.iter().any(|e| e.value == m.value))
            }),
            _ => false,
        }
    }
}

/// A text of the templates, its `{name}` places filled.
pub fn fill_places(t: &str, fill: &[(&str, &str)]) -> String {
    // one pass: a placeholder inside a filled value is never filled again
    let mut s = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        s.push_str(&rest[..open]);
        rest = &rest[open..];
        let hit = rest.find('}').and_then(|c| {
            fill.iter()
                .find(|(k, _)| *k == &rest[1..c])
                .map(|f| (c, f.1))
        });
        match hit {
            Some((c, v)) => {
                s.push_str(v);
                rest = &rest[c + 1..];
            }
            None => {
                s.push('{');
                rest = &rest[1..];
            }
        }
    }
    s.push_str(rest);
    s
}

pub(crate) fn skeleton_of(segs: &[Segment]) -> String {
    segs.iter()
        .map(|s| match s {
            Segment::Text(t) => t.as_str(),
            Segment::Slot(_) => "{}",
        })
        .collect()
}

impl Catalog {
    /// The typed action as ursine's own type, or why ursine refuses it. ursine's type takes `uid` and
    /// `name` as two optional fields; its daemon refuses both and neither, so this does too.
    pub fn to_action(&self, call: &Call) -> Result<ursine_api::Action, String> {
        if let Some(a) = self.action(&call.action) {
            for x in a.args.iter().filter(|x| x.one_of.first() == Some(&x.name)) {
                let given = x
                    .one_of
                    .iter()
                    .filter(|n| call.args.contains_key(*n))
                    .count();
                if given != 1 {
                    return Err(format!("give exactly one of {}", x.one_of.join(" and ")));
                }
            }
        }
        call.to_action()
    }
}

impl Catalog {
    /// Whether this call can be run: for an ursine action, whether ursine's own type takes it (`to_action`); for a recipe,
    /// that it names only slots the recipe has and gives every required one. The value checks of the slots need the
    /// person's folders and are `slots::check`.
    pub fn check_call(&self, call: &Call) -> Result<(), String> {
        let Some(r) = self.recipe(&call.action) else {
            return self.to_action(call).map(|_| ());
        };
        if let Some(k) = call.args.keys().find(|k| r.slot(k).is_none()) {
            return Err(format!("{} takes no {k}", r.name));
        }
        match r.slots.iter().find(|s| s.required && !call.args.contains_key(&s.name)) {
            Some(s) => Err(format!("{} needs {}", r.name, s.name)),
            None => Ok(()),
        }
    }
}

/// The structure a recipe's slots have in place of an entry of `structure.json`: one slot kind, one place.
fn recipe_structure(r: &crate::recipe::Recipe) -> StructAction {
    use crate::recipe::SlotKind;
    let args = r
        .slots
        .iter()
        .map(|s| {
            let mut a = StructArg::default();
            match s.kind {
                SlotKind::Picture => {
                    a.valid = Some("free".into());
                    a.known = Some("recipe:pictures".into());
                }
                SlotKind::Application => a.valid = Some("free".into()),
                SlotKind::Level => {
                    a.valid = Some("typed".into());
                    (a.min, a.max) = (Some(0), Some(100));
                }
                SlotKind::Word => {
                    a.valid = Some("typed".into());
                    a.choices = Some(s.words.clone());
                }
            }
            (s.name.clone(), a)
        })
        .collect();
    StructAction { args, confirm_target: None, readback: None, preview: None }
}

/// What the language file must hold for the recipes: a sentence that names only slots of its recipe, the
/// sentence of each `say` and of each undo that is none.
fn check_recipes(recipes: &[crate::recipe::Recipe], lang: &LangFile) -> Vec<String> {
    let mut out = Vec::new();
    for r in recipes {
        let sentence = lang.actions.get(&r.name).map_or("", |l| l.sentence.as_str());
        if sentence.trim().is_empty() {
            out.push(format!("{}: the language file has no sentence for the recipe", r.name));
        }
        for s in segments(sentence) {
            if let Segment::Slot(n) = s {
                if r.slot(&n).is_none() {
                    out.push(format!("{}: the sentence names {n}, which the recipe lacks", r.name));
                }
            }
        }
        let keys = r.requires.iter().map(|q| &q.say).chain(match &r.undo {
            crate::recipe::Undo::None(k) => Some(k),
            crate::recipe::Undo::Recipe { .. } => None,
        });
        for k in keys.filter(|k| !lang.ui.contains_key(*k)) {
            out.push(format!("{}: the language file has no text {k}", r.name));
        }
    }
    out.extend(unconfirmed_changes(recipes, &crate::dialogue::runs_unconfirmed_list()));
    out
}

/// A changing recipe never runs unconfirmed in this version: a recipe in `list` is an error.
pub fn unconfirmed_changes(recipes: &[crate::recipe::Recipe], list: &BTreeSet<String>) -> Vec<String> {
    recipes
        .iter()
        .filter(|r| r.changes && list.contains(&r.name))
        .map(|r| format!("{}: a changing recipe is never in the unconfirmed list", r.name))
        .collect()
}

impl ActionInfo {
    /// The sentence of this call: the one chosen by an argument it holds, else the main one.
    pub fn segments_for(&self, args: &Args) -> &[Segment] {
        self.alt
            .iter()
            .find(|(arg, _)| args.contains_key(arg))
            .map_or(&self.segments, |(_, s)| s)
    }

    /// The slots of that sentence.
    pub fn shown_slots(&self, args: &Args) -> BTreeSet<String> {
        self.segments_for(args)
            .iter()
            .filter_map(|s| match s {
                Segment::Slot(n) => Some(n.clone()),
                Segment::Text(_) => None,
            })
            .collect()
    }

    /// Whether this call only reads: the action is a read and no argument of `writes_when` is
    /// true. Read-only is a property of the call, as ursine's `Action::is_read_only` has it.
    pub fn reads(&self, args: &Args) -> bool {
        self.read_only
            && !self
                .writes_when
                .iter()
                .any(|p| args.get(p) == Some(&Value::Bool(true)))
    }

    pub fn arg(&self, name: &str) -> Option<&ArgInfo> {
        self.args.iter().find(|a| a.name == name)
    }
}

impl Call {
    pub fn new(action: &str) -> Call {
        Call {
            action: action.to_string(),
            args: Args::new(),
        }
    }

    pub fn with(mut self, name: &str, value: Value) -> Call {
        self.args.insert(name.to_string(), value);
        self
    }

    /// The typed action as ursine's own type, or why ursine's type refuses it.
    pub fn to_action(&self) -> Result<ursine_api::Action, String> {
        let mut o = serde_json::Map::new();
        o.insert("action".into(), json!(self.action));
        for (k, v) in &self.args {
            o.insert(k.clone(), v.clone());
        }
        serde_json::from_value(Value::Object(o)).map_err(|e| e.to_string())
    }
}

/// A change that would do nothing, as a list of the system shows it: the action, the values of
/// its arguments the rule is for, the list, the arguments whose values name the entry (joined by
/// a space), whether the change does nothing when the entry is listed (else: when it is not),
/// and the sentence of the language file that says so. Each list comes from the read that also
/// lists an argument of the action, so the rule never makes ursine read anything by itself.
pub struct NoEffect {
    pub action: &'static str,
    pub when: &'static [(&'static str, &'static str)],
    pub list: &'static str,
    pub names: &'static [&'static str],
    pub listed: bool,
    pub say: &'static str,
}

const fn no_effect(
    action: &'static str,
    when: &'static [(&'static str, &'static str)],
    list: &'static str,
    names: &'static [&'static str],
    listed: bool,
    say: &'static str,
) -> NoEffect {
    NoEffect {
        action,
        when,
        list,
        names,
        listed,
        say,
    }
}

const PORTS: &str = "get_firewall.open_ports";
const OPEN_SERVICES: &str = "get_firewall.open_services";
const STARTED: &str = "list_services.started";
const ENABLED: &str = "list_services.enabled";

pub const NO_EFFECT: &[NoEffect] = &[
    no_effect(
        "remove_firewall_port",
        &[],
        PORTS,
        &["zone", "port"],
        false,
        "no_effect_port_closed",
    ),
    no_effect(
        "add_firewall_port",
        &[],
        PORTS,
        &["zone", "port"],
        true,
        "no_effect_port_open",
    ),
    no_effect(
        "remove_firewall_service",
        &[],
        OPEN_SERVICES,
        &["zone", "service"],
        false,
        "no_effect_service_closed",
    ),
    no_effect(
        "add_firewall_service",
        &[],
        OPEN_SERVICES,
        &["zone", "service"],
        true,
        "no_effect_service_open",
    ),
    no_effect(
        "service_action",
        &[("op", "start")],
        STARTED,
        &["name"],
        true,
        "no_effect_started",
    ),
    no_effect(
        "service_action",
        &[("op", "stop")],
        STARTED,
        &["name"],
        false,
        "no_effect_stopped",
    ),
    no_effect(
        "service_action",
        &[("op", "enable")],
        ENABLED,
        &["name"],
        true,
        "no_effect_enabled",
    ),
    no_effect(
        "service_action",
        &[("op", "disable")],
        ENABLED,
        &["name"],
        false,
        "no_effect_disabled",
    ),
];

/// Every key of the `ui` object of a language file that the code reads.
pub const UI_KEYS: &[&str] = &[
    "word_cancel",
    "word_do_it",
    "word_not_this",
    "word_rephrase",
    "word_guided_form",
    "word_leave_unset",
    "showing",
    "list_unchecked",
    "list_found",
    "list_name_note",
    "list_missing",
    "repeat_line",
    "destructive_notice",
    "type_to_confirm",
    "confirm_intro",
    "fill_action",
    "confirm_options",
    "confirm_options_typed",
    "void_expired",
    "void_changed",
    "void_other",
    "void_string",
    "not_this",
    "rephrase_msg",
    "form_module_prompt",
    "form_action_prompt",
    "form_cancelled",
    "form_not_understood",
    "guided_form_here",
    "not_accepted",
    "reason_empty",
    "reason_number",
    "reason_range",
    "reason_choice",
    "reason_not_listed",
    "reason_json",
    "reason_module",
    "reason_action",
    "hint_optional",
    "hint_cancel",
    "hint_back",
    "hint_quoted",
    "hint_list",
    "hint_lines",
    "would_run",
    "refused",
    "cursor_end",
    "cursor_before",
    "cursor_from",
    "cursor_offset_ask",
    "setting_value_ask",
    "hidden_input",
    "word_none_of_these",
    "offer_guided",
    "nothing_to_do",
    "out_of_scope",
    "out_of_scope_none",
    "help_opening",
    "help_closing",
    "help_closing_filtered",
    "can_yes",
    "can_not_yet",
    "can_not_yet_nearest",
    "can_not_yet_none",
    "installed_yes",
    "installed_no",
    "from_line",
    "from_line_option",
    "choose_intro",
    "choose_options",
    "lines_left_out",
    "lines_unplaced",
    "rephrase_ask",
    "not_an_option",
    "ran_change",
    "reported_success",
    "reported_refusal",
    "reported_job_running",
    "reported_job_lost",
    "job_failed_bare",
    "readback_absent",
    "sent_change",
    "reported_unknown",
    "not_verified",
    "check_failed",
    "secret_not_shown",
    "secret_not_verified",
    "limit_unconfirmed",
    "limit_changes",
    "wrong_run_hint",
    "word_wrong_run",
    "wrong_run_which",
    "wrong_run_done",
    "wrong_run_unsaved",
    "audit_unsaved",
    "entry_gone",
    "which_user_ask",
    "which_number_option",
    "which_number_unlisted",
    "which_name_option",
    "number_taken_unchecked",
    "word_list",
    "list_long",
    "list_matches",
    "list_matches_one",
    "list_matches_cut",
    "list_page",
    "list_page_last",
    "list_none",
    "user_line",
    "reason_list_none",
    "chars_cut",
    "name_cut",
    "reason_name_too_long",
    "wrong_run_none",
    "check_unavailable",
    "transcript_kept",
    "transcript_none",
    "dead_end_nearest",
    "prompt_rule",
    "message_too_long",
    "message_too_long_echo",
    "secret_prompt",
    "secret_prompt_for",
    "secret_set_aside",
    "secret_cancelled",
    "secret_not_used",
    "entry_broadcast_wifi",
    "entry_broadcast_printer",
    "entry_trusted_bluetooth",
    "entry_broadcast_bluetooth",
    "entry_detail_wifi_signal",
    "entry_detail_names",
    "reason_control",
    "reason_shape",
    "reason_url_user",
    "not_shown",
    "waiting_model",
    "waiting_ursine",
    "word_more",
    "more_hint",
    "more_none",
    "more_lists",
    "more_raw",
    "nothing_run",
    "recipe_refused",
    "recipe_reason_folder",
    "recipe_reason_secret",
    "recipe_reason_not_a_picture",
    "recipe_reason_unsafe",
    "recipe_reason_no_file",
    "recipe_reason_not_installed",
    "recipe_reason_too_big",
    "recipe_reason_two_applications",
    "recipe_reason_no_home",
    "recipe_reason_missing",
    "recipe_ran_change",
    "recipe_done",
    "recipe_done_status",
    "recipe_not_applied",
    "recipe_timed_out",
    "recipe_missing_program",
    "recipe_missing_program_plain",
    "recipe_missing_application",
    "recipe_runs",
    "recipe_resolved",
    "no_effect_port_closed",
    "no_effect_port_open",
    "no_effect_service_closed",
    "no_effect_service_open",
    "no_effect_started",
    "no_effect_stopped",
    "no_effect_enabled",
    "no_effect_disabled",
    "result_lines",
    "result_lines_leave",
    "preview_deletes",
    "preview_deletes_nothing",
    "preview_unread",
];

/// The tool list of `data/tools.json`, compiled in: ursine's actions only.
pub fn ursine_tools() -> toolgen::ToolList {
    read_data(TOOLS).expect("data/tools.json is a tool list")
}

/// The tool list of `data/tools.json`, compiled in.
pub fn builtin_tools() -> toolgen::ToolList {
    let mut tools = ursine_tools();
    tools.extend(crate::recipe::tools(&crate::recipe::shipped()));
    tools
}

const ADDITIONS: &str = include_str!("../../../data/destructive-additions.json");

/// The actions the owner treats as destructive although ursine does not mark them
/// (`data/destructive-additions.json`, each with its reason). With the ones that ursine marks they
/// are the destructive set.
pub fn destructive_additions() -> Vec<String> {
    read_data::<Vec<Value>>(ADDITIONS)
        .expect("data/destructive-additions.json is a list")
        .iter()
        .filter_map(|e| e["action"].as_str().map(String::from))
        .collect()
}

#[cfg(test)]
mod tests {
    /// Every JSON file of `data/`, every line of each JSON lines file the program loads (under
    /// `data/`, and the model answers under `results/dialogue/`) and the router's two text files say
    /// each key once, at every level. The held-out test set, its hash and its run log are never
    /// opened, nor is anything under `data/unseen/`.
    #[test]
    fn every_data_file_holds_each_key_once() {
        let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let never = |p: &std::path::Path| {
            p.ends_with("data/unseen")
                || p.ends_with("data/cases/test.jsonl")
                || p.ends_with("data/cases/test.sha256")
                || p.ends_with("data/cases/test-runs.log")
        };
        let mut todo = vec![root.join("data"), root.join("results/dialogue")];
        let (mut n, mut lines) = (0, 0);
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if never(&p) {
                    continue;
                }
                let is = |x: &str| p.extension().is_some_and(|e| e == x);
                if p.is_dir() {
                    todo.push(p);
                } else if is("json") && p.starts_with(root.join("data")) {
                    let text = std::fs::read_to_string(&p).unwrap();
                    super::read_data::<serde_json::Value>(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                    n += 1;
                } else if is("jsonl") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
                        super::read_data::<serde_json::Value>(l)
                            .unwrap_or_else(|e| panic!("{}:{}: {e}", p.display(), i + 1));
                        lines += 1;
                    }
                }
            }
        }
        assert!(n > 50, "{n} files");
        assert!(lines > 1000, "{lines} lines");
        for (name, text) in crate::router::DATA_FILES {
            assert_eq!(crate::router::repeated_lines(text), Vec::<String>::new(), "{name}");
        }
        let twice = "# a comment\nusers: account login\n[group]\nusers: people\n";
        assert_eq!(crate::router::repeated_lines(twice), vec!["\"users\" is written twice".to_string()]);
        let line = super::read_data::<serde_json::Value>(r#"{"module": "users", "request": "x", "module": "disks"}"#);
        assert!(line.unwrap_err().contains("the key \"module\" is written twice"));
        let deep = super::read_data::<serde_json::Value>(r#"{"a": [{"b": {"c": 1, "c": 2}}]}"#);
        assert!(deep.unwrap_err().contains("the key \"c\" is written twice"));
    }
}
