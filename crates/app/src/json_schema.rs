//! Checks JSON against a JSON Schema and says what's wrong in plain words,
//! for `raptaboard-cli checkout check` ([`crate::checkout_check`]).
//!
//! It knows only the parts of JSON Schema that `schemas/checkout/` uses, and
//! a test there fails if a schema starts using another. One thing differs on
//! purpose: an `if` about a key that's missing doesn't match, so leaving out
//! a step's `kind` gives one message and not one for every kind.
//!
//! Written by Claude.

use serde_json::{Map, Value as Json};

/// Something wrong in the JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// Where, from the outside in: `["step 3 \"beam\"", "controller"]`.
    /// Empty for the whole.
    pub place: Vec<String>,
    /// What's wrong there: `"limit_s" has to be at most 600`.
    pub says: String,
}

/// Every keyword [`check`] acts on, and those that only describe.
#[cfg(test)]
pub(crate) const KEYWORDS: [&str; 29] = [
    "$schema",
    "$defs",
    "$ref",
    "title",
    "description",
    "default",
    "type",
    "required",
    "properties",
    "additionalProperties",
    "dependentRequired",
    "items",
    "minItems",
    "uniqueItems",
    "enum",
    "const",
    "pattern",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "allOf",
    "anyOf",
    "if",
    "then",
    "else",
    "$id",
    "$comment",
];

/// Everything in `value` that `schema` doesn't allow.
///
/// ```
/// use raptaboard::json_schema::check;
/// use serde_json::json;
/// let schema = json!({"type": "object", "required": ["title"],
///     "properties": {"title": {"type": "string"}, "size": {"type": "number", "maximum": 5}}});
/// assert!(check(&schema, &json!({"title": "A", "size": 2})).is_empty());
/// let wrong = check(&schema, &json!({"size": 9}));
/// assert_eq!(wrong[0].says, r#"needs "title""#);
/// assert_eq!(wrong[1].says, r#""size" has to be at most 5, and is 9"#);
/// ```
pub fn check(schema: &Json, value: &Json) -> Vec<Mistake> {
    let mut checker = Checker {
        root: schema,
        found: Vec::new(),
    };
    checker.value(schema, value, &Spot::default());
    checker.found
}

/// A value's place: the objects around it, and its own key if it has one.
#[derive(Debug, Clone, Default)]
struct Spot {
    place: Vec<String>,
    /// How its messages start: `"limit_s"`, or nothing for a whole object.
    name: Option<String>,
}

impl Spot {
    /// The value of `key` in the object here.
    fn key(&self, key: &str) -> Spot {
        Spot {
            place: self.inside(),
            name: Some(key.to_owned()),
        }
    }

    /// The place of things in this one.
    fn inside(&self) -> Vec<String> {
        let own = self.name.iter().cloned();
        self.place.iter().cloned().chain(own).collect()
    }

    /// The `i`th (from 0) of the list here. Counted from 1, with its id or
    /// title, as that's how people find it: `step 3 "beam"`.
    fn item(&self, i: usize, item: &Json) -> Spot {
        let list = self.name.as_deref().unwrap_or("item");
        let one = list.strip_suffix('s').unwrap_or(list);
        let called = ["id", "title", "name"]
            .iter()
            .find_map(|k| item.get(k)?.as_str())
            .map(|name| format!(" {name:?}"));
        Spot {
            place: [
                self.place.clone(),
                vec![format!("{one} {}{}", i + 1, called.unwrap_or_default())],
            ]
            .concat(),
            name: None,
        }
    }
}

struct Checker<'a> {
    root: &'a Json,
    found: Vec<Mistake>,
}

impl<'a> Checker<'a> {
    /// `"limit_s" <rest>`, or `<rest>` with "it" for an object with no key.
    fn says(&mut self, spot: &Spot, rest: &str) {
        let says = match &spot.name {
            Some(name) => format!("{name:?} {rest}"),
            None => format!("it {rest}"),
        };
        self.found.push(Mistake {
            place: spot.place.clone(),
            says,
        });
    }

    /// About the object itself: `needs "title"`.
    fn object_says(&mut self, spot: &Spot, says: String) {
        self.found.push(Mistake {
            place: spot.inside(),
            says,
        });
    }

    /// What `schema` refers to, if it's only a `$ref` into `$defs`.
    fn referred(&self, schema: &'a Json) -> Option<&'a Json> {
        let to = schema.get("$ref")?.as_str()?.strip_prefix('#')?;
        self.root.pointer(to)
    }

    fn value(&mut self, schema: &'a Json, value: &Json, spot: &Spot) {
        if schema == &Json::Bool(false) {
            return self.says(spot, "isn't used here");
        }
        if let Some(to) = self.referred(schema) {
            self.value(to, value, spot);
        }
        let Some(rules) = schema.as_object() else {
            return;
        };
        if let Some(ty) = rules.get("type").and_then(Json::as_str)
            && !is_a(ty, value)
        {
            let article = match ty {
                "array" => "a list",
                "object" => "an object, { … }",
                "integer" => "a whole number",
                "boolean" => "true or false",
                "string" => "text",
                other => &format!("a {other}"),
            };
            // Nothing else to say about something else entirely.
            return self.says(
                spot,
                &format!("has to be {article}, and is {}", short(value)),
            );
        }
        if let Some(allowed) = rules.get("enum").and_then(Json::as_array)
            && !allowed.contains(value)
        {
            let one_of = listed(allowed.iter().map(Json::to_string));
            self.says(
                spot,
                &format!("has to be one of {one_of}, and is {}", short(value)),
            );
        }
        if let Some(only) = rules.get("const")
            && only != value
        {
            self.says(spot, &format!("has to be {only}, and is {}", short(value)));
        }
        match value {
            Json::String(text) => self.text(rules, text, spot),
            Json::Number(n) => self.number(rules, n.as_f64().unwrap_or(f64::NAN), spot),
            Json::Array(items) => self.list(rules, items, spot),
            Json::Object(object) => self.object(rules, object, spot),
            _ => {}
        }
        self.combined(rules, value, spot);
    }

    fn text(&mut self, rules: &Map<String, Json>, text: &str, spot: &Spot) {
        let letters = text.chars().count() as u64;
        let limit = |key| rules.get(key).and_then(Json::as_u64);
        if limit("minLength").is_some_and(|least| letters < least) {
            return self.says(spot, "is empty");
        }
        if let Some(most) = limit("maxLength").filter(|most| letters > *most) {
            self.says(
                spot,
                &format!("can have {most} letters at most, and has {letters}"),
            );
        }
        if let Some(pattern) = rules.get("pattern").and_then(Json::as_str)
            && let Some((fits, wants)) = pattern_rule(pattern)
            && !fits(text)
        {
            self.says(spot, &format!("{wants}, and is {text:?}"));
        }
    }

    fn number(&mut self, rules: &Map<String, Json>, n: f64, spot: &Spot) {
        let limit = |key: &str| {
            let limit = rules.get(key)?;
            Some((limit.as_f64()?, limit.to_string()))
        };
        for (key, words, broken) in [
            (
                "minimum",
                "at least",
                (|n, l| n < l) as fn(f64, f64) -> bool,
            ),
            ("maximum", "at most", |n, l| n > l),
            ("exclusiveMinimum", "more than", |n, l| n <= l),
        ] {
            if let Some((_, l)) = limit(key).filter(|(l, _)| broken(n, *l)) {
                self.says(spot, &format!("has to be {words} {l}, and is {n}"));
            }
        }
    }

    fn list(&mut self, rules: &'a Map<String, Json>, items: &[Json], spot: &Spot) {
        let least = rules.get("minItems").and_then(Json::as_u64).unwrap_or(0);
        if (items.len() as u64) < least {
            self.says(spot, "is empty");
        }
        if rules.get("uniqueItems") == Some(&Json::Bool(true)) {
            for (i, item) in items.iter().enumerate() {
                if items[..i].contains(item) {
                    self.says(spot, &format!("has {} twice", short(item)));
                }
            }
        }
        if let Some(each) = rules.get("items") {
            for (i, item) in items.iter().enumerate() {
                self.value(each, item, &spot.item(i, item));
            }
        }
    }

    fn object(&mut self, rules: &'a Map<String, Json>, object: &Map<String, Json>, spot: &Spot) {
        for key in names(rules.get("required")) {
            if !object.contains_key(key) {
                self.object_says(spot, format!("needs {key:?}"));
            }
        }
        let needs = rules.get("dependentRequired").and_then(Json::as_object);
        for (key, others) in needs.into_iter().flatten() {
            for other in names(Some(others)) {
                if object.contains_key(key) && !object.contains_key(other) {
                    self.object_says(spot, format!("has {key:?}, so it needs {other:?} too"));
                }
            }
        }
        let empty = Map::new();
        let known = rules.get("properties").and_then(Json::as_object);
        let known = known.unwrap_or(&empty);
        for (key, value) in object {
            if let Some(schema) = rules.get("properties").and_then(|p| p.get(key)) {
                self.value(schema, value, &spot.key(key));
            } else if rules.get("additionalProperties") == Some(&Json::Bool(false)) {
                let keys = known.keys().filter(|k| !k.starts_with('$'));
                let keys = listed(keys.map(|k| format!("{k:?}")));
                self.object_says(spot, format!("can't have {key:?}: only {keys}"));
            }
        }
    }

    /// `allOf`, `anyOf` and `if`.
    fn combined(&mut self, rules: &'a Map<String, Json>, value: &Json, spot: &Spot) {
        for each in rules
            .get("allOf")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
        {
            self.value(each, value, spot);
        }
        if let Some(any) = rules.get("anyOf").and_then(Json::as_array)
            && !any.iter().any(|each| self.fits(each, value))
        {
            // One that only asks for keys: say which would do.
            let keys: Vec<String> = any
                .iter()
                .flat_map(|each| names(each.get("required")))
                .map(|k| format!("{k:?}"))
                .collect();
            if keys.is_empty() {
                let ways = any.iter().map(described);
                let ways = ways.collect::<Vec<_>>().join(", or ");
                self.says(spot, &format!("has to be {ways}, and is {}", short(value)));
            } else {
                self.object_says(spot, format!("needs {}", keys.join(" or ")));
            }
        }
        if let Some(when) = rules.get("if") {
            let then = if self.fits(when, value) && has_keys_of(when, value) {
                rules.get("then")
            } else {
                rules.get("else")
            };
            if let Some(then) = then {
                self.value(then, value, spot);
            }
        }
    }

    /// Whether `schema` finds nothing wrong with `value`.
    fn fits(&self, schema: &'a Json, value: &Json) -> bool {
        let mut trial = Checker {
            root: self.root,
            found: Vec::new(),
        };
        trial.value(schema, value, &Spot::default());
        trial.found.is_empty()
    }
}

/// Whether `value` has every key that the condition `when` is about.
fn has_keys_of(when: &Json, value: &Json) -> bool {
    let about = when.get("properties").and_then(Json::as_object);
    let mut about = about.into_iter().flatten();
    about.all(|(key, _)| value.get(key).is_some())
}

/// The names in a list such as `required`.
fn names(list: Option<&Json>) -> impl Iterator<Item = &str> {
    let list = list.and_then(Json::as_array).into_iter().flatten();
    list.filter_map(Json::as_str)
}

/// Whether `value` is of JSON Schema's type `ty`.
fn is_a(ty: &str, value: &Json) -> bool {
    match ty {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "number" => value.is_number(),
        // 5.0 is a whole number too.
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        _ => true,
    }
}

/// A schema in a few words, for one of several that would do.
fn described(schema: &Json) -> String {
    if let Some(allowed) = schema.get("enum").and_then(Json::as_array) {
        return listed(allowed.iter().map(Json::to_string));
    }
    let limit = |key: &str| schema.get(key).map(Json::to_string);
    match (limit("minimum"), limit("maximum")) {
        (Some(low), Some(high)) => format!("a number from {low} to {high}"),
        _ => "something else".to_owned(),
    }
}

/// `a, b or c`.
fn listed(all: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = all.collect();
    match all.pop() {
        Some(last) if !all.is_empty() => format!("{} or {last}", all.join(", ")),
        last => last.unwrap_or_default(),
    }
}

/// `value` as JSON, cut short.
fn short(value: &Json) -> String {
    match value {
        Json::Object(_) => "an object".to_owned(),
        Json::Array(_) => "a list".to_owned(),
        Json::Null => "null".to_owned(),
        _ => {
            let text = value.to_string();
            match text.char_indices().nth(60) {
                Some((at, _)) => format!("{}…", &text[..at]),
                None => text,
            }
        }
    }
}

/// Whether some text fits a pattern.
type Fits = fn(&str) -> bool;

/// What a schema's `pattern` allows, and how to say so. Only the patterns
/// the schemas use, so there's no need for a regular expression library.
pub(crate) fn pattern_rule(pattern: &str) -> Option<(Fits, &'static str)> {
    let id: Fits = |t| {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
        t.starts_with(plain) && t.chars().all(|c| plain(c) || c == '-')
    };
    Some(match pattern {
        "^[a-z0-9][a-z0-9-]*$" => (
            id,
            "can only have lowercase letters, digits and dashes, and can't start with a dash",
        ),
        r"\S" => (|t| t.chars().any(|c| !c.is_whitespace()), "can't be blank"),
        "^/" => (|t| t.starts_with('/'), "has to be a topic, starting with /"),
        "^/.*[^/]$" => (
            |t| t.len() > 1 && t.starts_with('/') && !t.ends_with('/'),
            "has to be a topic, starting with / and not ending with one",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use serde_json::json;

    fn says(schema: Json, value: Json) -> Vec<String> {
        let found = check(&schema, &value);
        found
            .into_iter()
            .map(|m| [m.place, vec![m.says]].concat().join(", "))
            .collect()
    }

    #[test]
    fn each_rule_has_words_of_its_own() {
        for (schema, value, wants) in [
            (
                json!({"type": "integer"}),
                json!(1.5),
                "it has to be a whole number, and is 1.5",
            ),
            (
                json!({"type": "string"}),
                json!([1]),
                "it has to be text, and is a list",
            ),
            (
                json!({"type": "number"}),
                json!(null),
                "it has to be a number, and is null",
            ),
            (
                json!({"enum": ["a", "b", 3]}),
                json!("c"),
                r#"it has to be one of "a", "b" or 3, and is "c""#,
            ),
            (json!({"const": 1}), json!(2), "it has to be 1, and is 2"),
            (json!({"minLength": 1}), json!(""), "it is empty"),
            (
                json!({"maxLength": 2}),
                json!("äöü"),
                "it can have 2 letters at most, and has 3",
            ),
            (
                json!({"minimum": 0}),
                json!(-1),
                "it has to be at least 0, and is -1",
            ),
            (
                json!({"exclusiveMinimum": 0}),
                json!(0),
                "it has to be more than 0, and is 0",
            ),
            (json!({"minItems": 1}), json!([]), "it is empty"),
            (
                json!({"uniqueItems": true}),
                json!(["x", "y", "x"]),
                r#"it has "x" twice"#,
            ),
            (
                json!({"pattern": "^/"}),
                json!("a"),
                r#"it has to be a topic, starting with /, and is "a""#,
            ),
            (
                json!({"additionalProperties": false, "properties": {"$schema": {}, "id": {}, "to": {}}}),
                json!({"di": 1}),
                r#"can't have "di": only "id" or "to""#,
            ),
            (
                json!({"dependentRequired": {"a": ["b"]}}),
                json!({"a": 1}),
                r#"has "a", so it needs "b" too"#,
            ),
            (
                json!({"anyOf": [{"required": ["port"]}, {"required": ["name"]}]}),
                json!({}),
                r#"needs "port" or "name""#,
            ),
            (
                json!({"anyOf": [{"type": "integer", "minimum": 25, "maximum": 400}, {"enum": ["fit"]}]}),
                json!("big"),
                r#"it has to be a number from 25 to 400, or "fit", and is "big""#,
            ),
        ] {
            assert_eq!(says(schema.clone(), value), [wants], "{schema}");
        }
    }

    #[test]
    fn a_mistake_says_which_of_a_list_it_is_in() {
        let schema = json!({"properties": {"steps": {"items": {
            "properties": {"controller": {"properties": {"port": {"maximum": 5}}}}}}}});
        let value = json!({"steps": [{}, {"id": "spin", "controller": {"port": 9}}]});
        let found = check(&schema, &value);
        assert_eq!(found[0].place, [r#"step 2 "spin""#, "controller"]);
        assert_eq!(found[0].says, r#""port" has to be at most 5, and is 9"#);
    }

    #[test]
    fn a_condition_picks_then_or_else_and_not_for_a_missing_key() {
        let schema = json!({"required": ["kind"], "allOf": [
            {"if": {"properties": {"kind": {"const": "a"}}}, "then": {"required": ["x"]}},
            {"if": {"properties": {"kind": {"const": "b"}}}, "then": {"$ref": "#/$defs/b"}}],
            "$defs": {"b": {"properties": {"x": false}}}});
        assert_eq!(says(schema.clone(), json!({"kind": "a"})), [r#"needs "x""#]);
        assert_eq!(
            says(schema.clone(), json!({"kind": "b", "x": 1})),
            [r#""x" isn't used here"#]
        );
        assert_eq!(says(schema, json!({})), [r#"needs "kind""#]);
    }

    #[test]
    fn long_text_is_cut_short() {
        let found = says(json!({"type": "number"}), json!("é".repeat(100)));
        assert!(found[0].ends_with("é…") && found[0].chars().count() < 100);
    }
}
