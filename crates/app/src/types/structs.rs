//! Turn WPILib struct values (`struct:Pose2d`, `struct:SwerveModuleState[]`)
//! into labelled fields the tree can show.
//!
//! A struct topic's value is packed bytes. The layout comes from a schema
//! a publisher sends on `/.schema/struct:<Name>`; [`StructDatabase`] holds
//! the schemas and [`DynamicStruct`] reads a value with one. This module only
//! decides how the result is labelled, so it can be tested without a server.

use nt4::Value;
use nt4::proto::structs::{
    Declaration, DynamicStruct, FieldDescriptor, FieldValue, StructDatabase, parse_schema,
};

use crate::types::format_number;

/// A decoded value, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// A single value as text, such as `1.5`, `true` or `kForward (1)`.
    Leaf(String),
    /// A struct or array: a short label and its named parts.
    Node {
        /// What it is, such as `Pose2d` or `SwerveModuleState[4]`.
        summary: String,
        /// Field names (or `[0]`, `[1]`, ... for arrays) and their values.
        children: Vec<(String, Shown)>,
    },
}

/// The struct name in a topic type: `struct:Pose2d[]` gives
/// `Some(("Pose2d", true))`, `double` gives `None`.
///
/// ```
/// use raptaboard::types::structs::struct_type;
/// assert_eq!(struct_type("struct:Pose2d"), Some(("Pose2d", false)));
/// assert_eq!(struct_type("struct:SwerveModuleState[]"), Some(("SwerveModuleState", true)));
/// assert_eq!(struct_type("double"), None);
/// ```
pub fn struct_type(ty: &str) -> Option<(&str, bool)> {
    let rest = ty.strip_prefix("struct:")?;
    Some(match rest.strip_suffix("[]") {
        Some(name) => (name, true),
        None => (rest, false),
    })
}

/// Structs WPILib 2027 renamed, by their 2026 and 2027 names. Their bytes are
/// laid out the same.
const RENAMED: [(&str, &str); 4] = [
    ("SwerveModuleState", "SwerveModuleVelocity"),
    ("ChassisSpeeds", "ChassisVelocities"),
    (
        "DifferentialDriveWheelSpeeds",
        "DifferentialDriveWheelVelocities",
    ),
    ("MecanumDriveWheelSpeeds", "MecanumDriveWheelVelocities"),
];

/// The name the server has a schema for: `name`, or the one WPILib gave the
/// struct in its other version, so that a widget saved with a 2026 robot
/// works with a 2027 one, and the other way round.
fn known<'n>(db: &StructDatabase, name: &'n str) -> &'n str {
    if db.find(name).is_some() {
        return name;
    }
    let other = RENAMED.iter().find_map(|&(old, new)| match name {
        _ if name == old => Some(new),
        _ if name == new => Some(old),
        _ => None,
    });
    other.filter(|o| db.find(o).is_some()).unwrap_or(name)
}

/// The other version's name for the field `field` of the struct `of`: 2026's
/// swerve modules have a `speed`, 2027's a `velocity`, and a few settings are
/// spelled differently.
fn other_field(of: &str, field: &str) -> Option<&'static str> {
    match (of, field) {
        ("SwerveModuleVelocity", "speed") => Some("velocity"),
        ("SwerveModuleState", "velocity") => Some("speed"),
        ("DifferentialDriveKinematics", "track_width") => Some("trackwidth"),
        ("DifferentialDriveKinematics", "trackwidth") => Some("track_width"),
        ("DifferentialDriveFeedforward", _) => {
            const NAMES: [[&str; 2]; 4] = [
                ["kVLinear", "kvLinear"],
                ["kALinear", "kaLinear"],
                ["kVAngular", "kvAngular"],
                ["kAAngular", "kaAngular"],
            ];
            NAMES.iter().find_map(|&[old, new]| match field {
                _ if field == old => Some(new),
                _ if field == new => Some(old),
                _ => None,
            })
        }
        _ => None,
    }
}

/// The field `name` of `s`, by either version's name.
fn field_of<'a>(s: &DynamicStruct<'a>, name: &str) -> Option<&'a FieldDescriptor> {
    s.field(name)
        .or_else(|| s.field(other_field(s.descriptor().name(), name)?))
}

/// Decode the bytes of a topic of type `ty`. `None` if it isn't a struct
/// type, its schema hasn't arrived yet, or the bytes don't fit the schema.
///
/// ```
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::{decode, Shown};
/// let mut db = StructDatabase::new();
/// db.add("Rotation2d", "double value").unwrap();
/// let bytes = 0.5f64.to_le_bytes();
/// let Some(Shown::Node { summary, children }) = decode(&db, "struct:Rotation2d", &bytes) else {
///     panic!()
/// };
/// assert_eq!(summary, "Rotation2d");
/// assert_eq!(children, vec![("value".to_string(), Shown::Leaf("0.5".into()))]);
/// ```
pub fn decode(db: &StructDatabase, ty: &str, bytes: &[u8]) -> Option<Shown> {
    let (name, array) = struct_type(ty)?;
    let name = known(db, name);
    if array {
        let items = DynamicStruct::array(db, name, bytes)?;
        Some(Shown::Node {
            summary: format!("{name}[{}]", items.len()),
            children: items
                .iter()
                .enumerate()
                .map(|(i, s)| (format!("[{i}]"), show_struct(s)))
                .collect(),
        })
    } else {
        Some(show_struct(&DynamicStruct::new(db, name, bytes)?))
    }
}

/// One field of a struct value, as a plain NT value: `path` names the field
/// and any structs it's inside, such as `["translation", "x"]` in a
/// `Pose2d`. `schema` is the struct's name (`Pose2d`). `None` if the schema
/// hasn't arrived, the path doesn't name a field, or the field is a whole
/// struct.
///
/// This is how a widget bound to a struct field (Elastic's `struct_meta`)
/// gets its value.
///
/// ```
/// use nt4::Value;
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::field_value;
/// let mut db = StructDatabase::new();
/// db.add("Translation2d", "double x;double y").unwrap();
/// let bytes: Vec<u8> = [1.5f64, -2.0].iter().flat_map(|d| d.to_le_bytes()).collect();
/// let x = field_value(&db, "Translation2d", &bytes, &["x".to_string()]);
/// assert_eq!(x, Some(Value::Double(1.5)));
/// ```
pub fn field_value(
    db: &StructDatabase,
    schema: &str,
    bytes: &[u8],
    path: &[String],
) -> Option<Value> {
    let (s, field) = find_field(db, schema, bytes, path)?;
    as_nt_value(s.value(field)?)
}

/// Like [`field_value`], with the enum's name for the value from the
/// schema when the field is an enum and names it (`None` otherwise).
///
/// ```
/// use nt4::Value;
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::field_value_named;
/// let mut db = StructDatabase::new();
/// db.add("Arm", "enum {kStow=0, kIntake=3} uint8 mode").unwrap();
/// let mode = vec!["mode".to_string()];
/// assert_eq!(
///     field_value_named(&db, "Arm", &[3], &mode),
///     Some((Value::Int(3), Some("kIntake".to_string())))
/// );
/// assert_eq!(field_value_named(&db, "Arm", &[9], &mode), Some((Value::Int(9), None)));
/// ```
pub fn field_value_named(
    db: &StructDatabase,
    schema: &str,
    bytes: &[u8],
    path: &[String],
) -> Option<(Value, Option<String>)> {
    let (s, field) = find_field(db, schema, bytes, path)?;
    let value = as_nt_value(s.value(field)?)?;
    let name = match value {
        Value::Int(n) => field.enum_name(n).map(str::to_owned),
        _ => None,
    };
    Some((value, name))
}

/// What the schema says about one struct field: its type, whether it's an
/// array, and its enum names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInfo {
    /// The type as the schema writes it: `double`, `uint8`, `Translation2d`.
    pub type_name: String,
    /// The array length for an array field (`double v[4]`).
    pub array: Option<usize>,
    /// The enum's names and numbers, in schema order; empty if not an enum.
    pub enum_values: Vec<(String, i64)>,
}

impl FieldInfo {
    /// Whether the field is an enum.
    pub fn is_enum(&self) -> bool {
        !self.enum_values.is_empty()
    }

    /// The type in a few words: `double`, `enum uint8`, `double[4]`.
    ///
    /// ```
    /// use nt4::proto::structs::StructDatabase;
    /// use raptaboard::types::structs::field_info;
    /// let mut db = StructDatabase::new();
    /// db.add("Arm", "enum {kStow=0, kIntake=3} uint8 mode; double v[4]").unwrap();
    /// let info = |f: &str| field_info(&db, "Arm", &[f.to_string()]).unwrap().label();
    /// assert_eq!(info("mode"), "enum uint8");
    /// assert_eq!(info("v"), "double[4]");
    /// ```
    pub fn label(&self) -> String {
        let kind = if self.is_enum() { "enum " } else { "" };
        match self.array {
            Some(n) => format!("{kind}{}[{n}]", self.type_name),
            None => format!("{kind}{}", self.type_name),
        }
    }

    /// The enum's names and numbers on one line: `kStow = 0, kIntake = 3`.
    pub fn enum_list(&self) -> String {
        self.enum_values
            .iter()
            .map(|(name, n)| format!("{name} = {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What the schema says about the field `path` names in the struct
/// `schema`. Needs only the schemas, not a value. Array items in the path
/// (`[0]`, as the tree names them) step into the array; a path ending in
/// one describes a single item.
///
/// ```
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::field_info;
/// let mut db = StructDatabase::new();
/// db.add("Arm", "enum {kStow=0, kIntake=3} uint8 mode; double angle").unwrap();
/// let mode = field_info(&db, "Arm", &["mode".to_string()]).unwrap();
/// assert_eq!(mode.type_name, "uint8");
/// assert_eq!(mode.enum_list(), "kStow = 0, kIntake = 3");
/// assert!(field_info(&db, "Arm", &["speed".to_string()]).is_none());
/// ```
pub fn field_info(db: &StructDatabase, schema: &str, path: &[String]) -> Option<FieldInfo> {
    let mut s = db.find(known(db, schema))?;
    let mut field = None;
    let mut item = false;
    for name in path {
        if name.starts_with('[') {
            item = true;
            continue;
        }
        if let Some(f) = field {
            s = db.nested(f)?;
        }
        let found = s.field(name);
        field = Some(found.or_else(|| s.field(other_field(s.name(), name)?))?);
        item = false;
    }
    let field = field?;
    Some(FieldInfo {
        type_name: field.type_name().to_owned(),
        array: (field.is_array() && !item).then(|| field.array_size()),
        enum_values: field.enum_values().to_vec(),
    })
}

/// Whether the field `path` names in the struct `schema` is an enum. Needs
/// only the schemas, not a value.
///
/// ```
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::is_enum_field;
/// let mut db = StructDatabase::new();
/// db.add("Arm", "enum {kStow=0, kIntake=3} uint8 mode; double angle").unwrap();
/// assert!(is_enum_field(&db, "Arm", &["mode".to_string()]));
/// assert!(!is_enum_field(&db, "Arm", &["angle".to_string()]));
/// ```
pub fn is_enum_field(db: &StructDatabase, schema: &str, path: &[String]) -> bool {
    field_info(db, schema, path).is_some_and(|f| f.is_enum())
}

/// The array index in a path step written `[2]`, as the tree names array
/// items.
fn item_index(step: &str) -> Option<usize> {
    step.strip_prefix('[')?.strip_suffix(']')?.parse().ok()
}

/// A whole struct inside a struct value, as if it were a topic of its
/// own: its NT type (`struct:Translation2d`, or `struct:Translation2d[]`
/// for an array of them) and its bytes. `path` names it inside `bytes`, a
/// struct of `schema` (or an array of them, the path starting `[i]`): a
/// nested struct (`["translation"]`), an item of a struct array topic
/// (`["[2]"]`), or an array field or one of its items (`["modules"]`,
/// `["modules", "[1]"]`). `None` if it isn't a whole struct.
///
/// This is how a widget bound to a nested struct gets its value: a Struct,
/// Field or 3D Pose reads the bytes as it would a topic of that type.
///
/// ```
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::nested_struct;
/// let mut db = StructDatabase::new();
/// db.add("Translation2d", "double x;double y").unwrap();
/// db.add("Rotation2d", "double value").unwrap();
/// db.add("Pose2d", "Translation2d translation;Rotation2d rotation").unwrap();
/// let bytes: Vec<u8> = [1.0f64, 2.0, 0.5].iter().flat_map(|d| d.to_le_bytes()).collect();
/// let (ty, inner) = nested_struct(&db, "Pose2d", &bytes, &["translation".into()]).unwrap();
/// assert_eq!(ty, "struct:Translation2d");
/// assert_eq!(inner, bytes[..16]);
/// assert!(nested_struct(&db, "Pose2d", &bytes, &["translation".into(), "x".into()]).is_none());
/// ```
pub fn nested_struct(
    db: &StructDatabase,
    schema: &str,
    bytes: &[u8],
    path: &[String],
) -> Option<(String, Vec<u8>)> {
    let (last, parents) = path.split_last()?;
    if let Some(i) = item_index(last) {
        // An item: of the topic's own array, or of an array field.
        let (name, array_bytes) = if parents.is_empty() {
            (known(db, schema).to_owned(), bytes.to_vec())
        } else {
            let (ty, b) = nested_struct(db, schema, bytes, parents)?;
            let (name, true) = struct_type(&ty)? else {
                return None;
            };
            (name.to_owned(), b)
        };
        let item = DynamicStruct::array(db, &name, &array_bytes)?
            .into_iter()
            .nth(i)?;
        return Some((format!("struct:{name}"), item.data().to_vec()));
    }
    let (s, field) = find_field(db, schema, bytes, path)?;
    match s.value(field)? {
        FieldValue::Struct(inner) => Some((
            format!("struct:{}", inner.descriptor().name()),
            inner.data().to_vec(),
        )),
        FieldValue::Array(items) => {
            let mut name = None;
            let mut all = Vec::new();
            for item in items {
                let FieldValue::Struct(inner) = item else {
                    return None;
                };
                name.get_or_insert_with(|| inner.descriptor().name().to_owned());
                all.extend_from_slice(inner.data());
            }
            Some((format!("struct:{}[]", name?), all))
        }
        _ => None,
    }
}

/// The struct holding the field `path` names, and that field. Steps like
/// `[2]` pick an item: first in the path for a struct array topic
/// (`Pose2d[]`), or after a field that's an array of structs.
fn find_field<'a>(
    db: &'a StructDatabase,
    schema: &str,
    bytes: &'a [u8],
    path: &[String],
) -> Option<(DynamicStruct<'a>, &'a FieldDescriptor)> {
    let schema = known(db, schema);
    let (mut s, rest) = match path.first().and_then(|p| item_index(p)) {
        Some(i) => (
            DynamicStruct::array(db, schema, bytes)?
                .into_iter()
                .nth(i)?,
            &path[1..],
        ),
        None => (DynamicStruct::new(db, schema, bytes)?, path),
    };
    let (last, parents) = rest.split_last()?;
    let mut steps = parents.iter().peekable();
    while let Some(name) = steps.next() {
        let field = field_of(&s, name)?;
        match steps.peek().and_then(|next| item_index(next)) {
            Some(i) => {
                steps.next();
                s = s.get_struct(field, i)?;
            }
            None => match s.value(field)? {
                FieldValue::Struct(inner) => s = inner,
                _ => return None,
            },
        }
    }
    let field = field_of(&s, last)?;
    Some((s, field))
}

/// A field path as one piece of text: `translation.x`, or `[2].translation.x`
/// with array items written straight after what they index.
///
/// ```
/// use raptaboard::types::structs::path_text;
/// let path = ["[2]", "translation", "x"].map(String::from);
/// assert_eq!(path_text(&path), "[2].translation.x");
/// assert_eq!(path_text(&["points", "[1]", "y"].map(String::from)), "points[1].y");
/// ```
pub fn path_text(path: &[String]) -> String {
    let mut text = String::new();
    for step in path {
        if !text.is_empty() && !step.starts_with('[') {
            text.push('.');
        }
        text.push_str(step);
    }
    text
}

/// A struct field's value as an NT value. Whole structs and mixed arrays
/// have no plain NT form.
fn as_nt_value(v: FieldValue<'_>) -> Option<Value> {
    Some(match v {
        FieldValue::Bool(b) => Value::Boolean(b),
        FieldValue::Int(n) => Value::Int(n),
        FieldValue::Uint(n) => Value::Int(i64::try_from(n).ok()?),
        FieldValue::Float(f) => Value::Float(f),
        FieldValue::Double(d) => Value::Double(d),
        FieldValue::String(s) => Value::String(s.into_owned()),
        FieldValue::Struct(_) => return None,
        FieldValue::Array(items) => {
            let items: Vec<Value> = items.into_iter().map(as_nt_value).collect::<Option<_>>()?;
            let all = |f: fn(&Value) -> bool| items.iter().all(f);
            if all(|v| matches!(v, Value::Boolean(_))) {
                Value::BooleanArray(
                    items
                        .iter()
                        .filter_map(|v| match v {
                            Value::Boolean(b) => Some(*b),
                            _ => None,
                        })
                        .collect(),
                )
            } else if all(|v| matches!(v, Value::Int(_))) {
                Value::IntArray(
                    items
                        .iter()
                        .filter_map(|v| match v {
                            Value::Int(n) => Some(*n),
                            _ => None,
                        })
                        .collect(),
                )
            } else if all(|v| matches!(v, Value::Float(_))) {
                Value::FloatArray(
                    items
                        .iter()
                        .filter_map(|v| match v {
                            Value::Float(f) => Some(*f),
                            _ => None,
                        })
                        .collect(),
                )
            } else if all(|v| matches!(v, Value::Double(_))) {
                Value::DoubleArray(
                    items
                        .iter()
                        .filter_map(|v| match v {
                            Value::Double(d) => Some(*d),
                            _ => None,
                        })
                        .collect(),
                )
            } else {
                return None;
            }
        }
    })
}

/// The NT type string for a value, as servers announce it: `double`,
/// `boolean[]` and so on. Used as a widget's `data_type`.
///
/// ```
/// use nt4::Value;
/// use raptaboard::types::structs::nt_type_name;
/// assert_eq!(nt_type_name(&Value::Double(1.0)), "double");
/// assert_eq!(nt_type_name(&Value::IntArray(vec![])), "int[]");
/// ```
pub fn nt_type_name(v: &Value) -> &'static str {
    match v {
        Value::Boolean(_) => "boolean",
        Value::Double(_) => "double",
        Value::Float(_) => "float",
        Value::Int(_) => "int",
        Value::String(_) => "string",
        Value::Raw(_) => "raw",
        Value::BooleanArray(_) => "boolean[]",
        Value::DoubleArray(_) => "double[]",
        Value::FloatArray(_) => "float[]",
        Value::IntArray(_) => "int[]",
        Value::StringArray(_) => "string[]",
    }
}

fn show_struct(s: &DynamicStruct<'_>) -> Shown {
    let desc = s.descriptor();
    let children =
        desc.fields()
            .iter()
            .filter_map(|field| {
                let value = s.value(field)?;
                let shown = match value {
                    // Enum fields show the name the schema gives the number.
                    FieldValue::Int(n) if !field.enum_values().is_empty() => {
                        Shown::Leaf(enum_label(field.enum_name(n), n))
                    }
                    FieldValue::Uint(n) if !field.enum_values().is_empty() => Shown::Leaf(
                        enum_label(i64::try_from(n).ok().and_then(|n| field.enum_name(n)), n),
                    ),
                    other => show_field(other),
                };
                Some((field.name().to_owned(), shown))
            })
            .collect();
    Shown::Node {
        summary: desc.name().to_owned(),
        children,
    }
}

fn enum_label(name: Option<&str>, n: impl std::fmt::Display) -> String {
    match name {
        Some(name) => format!("{name} ({n})"),
        None => n.to_string(),
    }
}

fn show_field(value: FieldValue<'_>) -> Shown {
    match value {
        FieldValue::Bool(b) => Shown::Leaf(b.to_string()),
        FieldValue::Int(n) => Shown::Leaf(n.to_string()),
        FieldValue::Uint(n) => Shown::Leaf(n.to_string()),
        FieldValue::Float(f) => Shown::Leaf(format_number(f64::from(f))),
        FieldValue::Double(d) => Shown::Leaf(format_number(d)),
        FieldValue::String(s) => Shown::Leaf(format!("\"{s}\"")),
        FieldValue::Struct(s) => show_struct(&s),
        FieldValue::Array(items) => Shown::Node {
            summary: format!("[{}]", items.len()),
            children: items
                .into_iter()
                .enumerate()
                .map(|(i, v)| (format!("[{i}]"), show_field(v)))
                .collect(),
        },
    }
}

/// How deep nested struct types are opened in a schema, to stop a schema
/// that names itself from going on forever.
const MAX_SCHEMA_DEPTH: usize = 8;

/// Describe a struct schema field by field, for reviewing it in the tree.
///
/// Each field shows its type (`double`, `uint8[4]`, `int32:3` for a bit
/// field). Enum fields open into their `name = value` list. Fields whose type
/// is another struct open into that struct's schema when `db` has it.
///
/// ```
/// use nt4::proto::structs::StructDatabase;
/// use raptaboard::types::structs::{describe_schema, Shown};
/// let db = StructDatabase::new();
/// let Shown::Node { summary, children } =
///     describe_schema(&db, "enum {kOff=0, kOn=1} uint8 mode;double x").unwrap()
/// else {
///     panic!()
/// };
/// assert_eq!(summary, "2 fields");
/// assert_eq!(children[1], ("x".to_string(), Shown::Leaf("double".into())));
/// ```
pub fn describe_schema(db: &StructDatabase, schema: &str) -> Result<Shown, String> {
    describe_at_depth(db, schema, 0)
}

fn describe_at_depth(db: &StructDatabase, schema: &str, depth: usize) -> Result<Shown, String> {
    let decls = parse_schema(schema)?;
    let summary = match decls.len() {
        1 => "1 field".to_owned(),
        n => format!("{n} fields"),
    };
    let children = decls
        .iter()
        .map(|d| (d.name.clone(), describe_field(db, d, depth)))
        .collect();
    Ok(Shown::Node { summary, children })
}

fn describe_field(db: &StructDatabase, d: &Declaration, depth: usize) -> Shown {
    let mut ty = d.type_name.clone();
    if d.array_size != 1 {
        ty.push_str(&format!("[{}]", d.array_size));
    }
    if d.bit_width != 0 {
        ty.push_str(&format!(":{}", d.bit_width));
    }
    if !d.enum_values.is_empty() {
        return Shown::Node {
            summary: format!("{ty} enum ({} values)", d.enum_values.len()),
            children: d
                .enum_values
                .iter()
                .map(|(name, value)| (name.clone(), Shown::Leaf(value.to_string())))
                .collect(),
        };
    }
    // A nested struct opens into its own schema, if the server has sent it.
    let nested = (depth < MAX_SCHEMA_DEPTH)
        .then(|| db.find(&d.type_name))
        .flatten()
        .and_then(|desc| describe_at_depth(db, desc.schema(), depth + 1).ok());
    match nested {
        Some(Shown::Node { children, .. }) => Shown::Node {
            summary: ty,
            children,
        },
        _ => Shown::Leaf(ty),
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn doubles(values: &[f64]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn wpilib_db() -> StructDatabase {
        let mut db = StructDatabase::new();
        // The schemas robot code publishes, in the order the sim sent them.
        db.add("SwerveModuleState", "double speed;Rotation2d angle")
            .unwrap();
        db.add("Rotation2d", "double value").unwrap();
        db.add("Pose2d", "Translation2d translation;Rotation2d rotation")
            .unwrap();
        db.add("Translation2d", "double x;double y").unwrap();
        db
    }

    fn leaf(s: &str) -> Shown {
        Shown::Leaf(s.into())
    }

    fn path(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn structs_wpilib_renamed_are_read_by_either_name() {
        let path = |p: &[&str]| p.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let raw = |v: &[f64]| v.iter().flat_map(|d| d.to_le_bytes()).collect::<Vec<u8>>();
        let modules = raw(&[2.0, 0.5, -1.0, 0.25]);
        for (sent, field, saved, saved_field) in [
            (
                "SwerveModuleVelocity",
                "velocity",
                "SwerveModuleState",
                "speed",
            ),
            (
                "SwerveModuleState",
                "speed",
                "SwerveModuleVelocity",
                "velocity",
            ),
        ] {
            let mut db = StructDatabase::new();
            db.add("Rotation2d", "double value").unwrap();
            db.add(sent, &format!("double {field};Rotation2d angle"))
                .unwrap();
            for name in [field, saved_field] {
                let at = path(&["[1]", name]);
                let value = field_value(&db, saved, &modules, &at);
                assert_eq!(value, Some(Value::Double(-1.0)), "{saved} {name}");
                assert!(field_info(&db, saved, &path(&[name])).is_some());
            }
            assert!(field_value(&db, saved, &modules, &path(&["[1]", "nope"])).is_none());
            let (ty, one) = nested_struct(&db, saved, &modules, &path(&["[1]"])).unwrap();
            assert_eq!((ty, one), (format!("struct:{sent}"), raw(&[-1.0, 0.25])));
            let all = decode(&db, &format!("struct:{saved}[]"), &modules);
            let Some(Shown::Node { summary, .. }) = all else {
                panic!("{all:?}")
            };
            assert_eq!(summary, format!("{sent}[2]"));
        }
        let mut db = StructDatabase::new();
        for (name, schema, saved) in [
            (
                "DifferentialDriveKinematics",
                "double trackwidth",
                "track_width",
            ),
            (
                "DifferentialDriveFeedforward",
                "double kvLinear",
                "kVLinear",
            ),
        ] {
            db.add(name, schema).unwrap();
            let value = field_value(&db, name, &raw(&[0.6]), &path(&[saved]));
            assert_eq!(value, Some(Value::Double(0.6)), "{name}");
        }
        db.add("Arm", "double velocity").unwrap();
        let speed = path(&["speed"]);
        assert!(field_value(&db, "Arm", &raw(&[1.0]), &speed).is_none());
        assert!(decode(&db, "struct:ChassisSpeeds", &raw(&[1.0, 2.0, 3.0])).is_none());
    }

    #[test]
    fn struct_fields_read_by_path() {
        let db = wpilib_db();
        // Pose2d: translation (x, y), rotation (value).
        let pose = doubles(&[1.5, -2.0, 0.25]);
        let field = |p: &[&str]| field_value(&db, "Pose2d", &pose, &path(p));
        assert_eq!(field(&["translation", "x"]), Some(Value::Double(1.5)));
        assert_eq!(field(&["translation", "y"]), Some(Value::Double(-2.0)));
        assert_eq!(field(&["rotation", "value"]), Some(Value::Double(0.25)));
        // A whole struct, a missing field, a path through a number, no path.
        assert_eq!(field(&["translation"]), None);
        assert_eq!(field(&["heading"]), None);
        assert_eq!(field(&["translation", "x", "more"]), None);
        assert_eq!(field(&[]), None);
        // An unknown schema or too few bytes.
        assert_eq!(field_value(&db, "Pose3d", &pose, &path(&["x"])), None);
        assert_eq!(
            field_value(&db, "Pose2d", &pose[..8], &path(&["translation", "x"])),
            None
        );
    }

    #[test]
    fn struct_field_types_become_nt_types() {
        let mut db = StructDatabase::new();
        db.add("Mixed", "bool on;int16 n;float f;double d[2];char name[4]")
            .unwrap();
        let mut bytes = vec![1u8];
        bytes.extend((-3i16).to_le_bytes());
        bytes.extend(0.5f32.to_le_bytes());
        bytes.extend(doubles(&[1.0, 2.0]));
        bytes.extend(b"abc\0");
        let field = |name: &str| field_value(&db, "Mixed", &bytes, &path(&[name])).unwrap();
        assert_eq!(field("on"), Value::Boolean(true));
        assert_eq!(field("n"), Value::Int(-3));
        assert_eq!(field("f"), Value::Float(0.5));
        assert_eq!(field("d"), Value::DoubleArray(vec![1.0, 2.0]));
        assert_eq!(field("name"), Value::String("abc".into()));
        assert_eq!(nt_type_name(&field("on")), "boolean");
        assert_eq!(nt_type_name(&field("d")), "double[]");
    }

    fn node(summary: &str, children: Vec<(&str, Shown)>) -> Shown {
        Shown::Node {
            summary: summary.into(),
            children: children
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        }
    }

    #[test]
    fn pose2d_shows_nested_fields() {
        let db = wpilib_db();
        let shown = decode(&db, "struct:Pose2d", &doubles(&[1.5, -2.0, 0.25])).unwrap();
        assert_eq!(
            shown,
            node(
                "Pose2d",
                vec![
                    (
                        "translation",
                        node("Translation2d", vec![("x", leaf("1.5")), ("y", leaf("-2"))])
                    ),
                    (
                        "rotation",
                        node("Rotation2d", vec![("value", leaf("0.25"))])
                    ),
                ]
            )
        );
    }

    #[test]
    fn struct_arrays_number_their_items() {
        let db = wpilib_db();
        let bytes = doubles(&[1.0, 0.1, 2.0, 0.2]);
        let Some(Shown::Node { summary, children }) =
            decode(&db, "struct:SwerveModuleState[]", &bytes)
        else {
            panic!("expected a node")
        };
        assert_eq!(summary, "SwerveModuleState[2]");
        assert_eq!(children.len(), 2);
        assert_eq!(children[1].0, "[1]");
        assert_eq!(
            children[1].1,
            node(
                "SwerveModuleState",
                vec![
                    ("speed", leaf("2")),
                    ("angle", node("Rotation2d", vec![("value", leaf("0.2"))])),
                ]
            )
        );
    }

    #[test]
    fn enums_arrays_and_text() {
        let mut db = StructDatabase::new();
        db.add(
            "Mixed",
            "enum {kOff=0, kOn=1} int8 mode;int32 counts[3];char label[4];bool ok",
        )
        .unwrap();
        let mut bytes = vec![1u8];
        for n in [7i32, 8, 9] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(b"arm\0");
        bytes.push(1);
        assert_eq!(
            decode(&db, "struct:Mixed", &bytes).unwrap(),
            node(
                "Mixed",
                vec![
                    ("mode", leaf("kOn (1)")),
                    (
                        "counts",
                        node(
                            "[3]",
                            vec![("[0]", leaf("7")), ("[1]", leaf("8")), ("[2]", leaf("9"))]
                        )
                    ),
                    ("label", leaf("\"arm\"")),
                    ("ok", leaf("true")),
                ]
            )
        );
    }

    #[test]
    fn schema_lists_enum_values_and_opens_nested_structs() {
        let db = wpilib_db();
        assert_eq!(
            describe_schema(
                &db,
                "enum {kIdle=0, kFault=-1} int8 health;double t[2];uint8 flags:3;Rotation2d heading",
            )
            .unwrap(),
            node(
                "4 fields",
                vec![
                    (
                        "health",
                        node("int8 enum (2 values)", vec![("kIdle", leaf("0")), ("kFault", leaf("-1"))])
                    ),
                    ("t", leaf("double[2]")),
                    ("flags", leaf("uint8:3")),
                    ("heading", node("Rotation2d", vec![("value", leaf("double"))])),
                ]
            )
        );
        // A struct type whose schema hasn't arrived stays a plain type name.
        assert_eq!(
            describe_schema(&db, "Unknown thing").unwrap(),
            node("1 field", vec![("thing", leaf("Unknown"))])
        );
        assert!(describe_schema(&db, "int32 a[]").is_err());
    }

    #[test]
    fn missing_schema_or_short_data_is_none() {
        let db = wpilib_db();
        assert_eq!(decode(&db, "struct:Unknown", &[0; 8]), None);
        assert_eq!(decode(&db, "struct:Pose2d", &[0; 8]), None);
        assert_eq!(decode(&db, "struct:SwerveModuleState[]", &[0; 17]), None);
        assert_eq!(decode(&db, "double", &[0; 8]), None);
    }

    #[test]
    fn enum_fields_are_found_inside_nested_structs() {
        let mut db = StructDatabase::new();
        db.add("Arm", "enum {kStow=0, kIntake=3} uint8 mode; double angle")
            .unwrap();
        db.add("Robot", "Arm arm; double speed").unwrap();
        let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_enum_field(&db, "Robot", &path(&["arm", "mode"])));
        assert!(!is_enum_field(&db, "Robot", &path(&["arm", "angle"])));
        assert!(!is_enum_field(&db, "Robot", &path(&["speed", "mode"])));
        assert!(!is_enum_field(&db, "Robot", &path(&[])));
        assert!(!is_enum_field(&db, "Unknown", &path(&["mode"])));
        // Values two levels down show by name, number or both.
        let bytes = [3u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mode = path(&["arm", "mode"]);
        assert_eq!(
            field_value_named(&db, "Robot", &bytes, &mode),
            Some((Value::Int(3), Some("kIntake".into())))
        );
    }

    #[test]
    fn robot_2027_test_enums_are_found() {
        // The schema robot-2027's dashboard_test_topics.py publishes.
        let mut db = StructDatabase::new();
        db.add(
            "DashTestMode",
            "enum {kIdle=0, kIntake=1, kShoot=2, kClimb=3} uint8 mode;\
             enum {kOk=0, kWarn=1, kFault=-1} int8 health;double elapsed_s",
        )
        .unwrap();
        let one = |name: &str| vec![name.to_string()];
        assert!(is_enum_field(&db, "DashTestMode", &one("mode")));
        assert!(is_enum_field(&db, "DashTestMode", &one("health")));
        assert!(!is_enum_field(&db, "DashTestMode", &one("elapsed_s")));
    }

    #[test]
    fn field_info_walks_nested_structs_and_arrays() {
        let mut db = StructDatabase::new();
        db.add("Translation2d", "double x;double y").unwrap();
        db.add(
            "Path",
            "Translation2d points[3]; enum {kA=1, kB=2} int8 kind; Translation2d end",
        )
        .unwrap();
        let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let info = |p: &[&str]| field_info(&db, "Path", &path(p));
        assert_eq!(info(&["points"]).unwrap().label(), "Translation2d[3]");
        // One item of the array, and a field inside it.
        assert_eq!(info(&["points", "[1]"]).unwrap().label(), "Translation2d");
        assert_eq!(info(&["points", "[1]", "x"]).unwrap().label(), "double");
        assert_eq!(info(&["end", "y"]).unwrap().label(), "double");
        let kind = info(&["kind"]).unwrap();
        assert_eq!(kind.label(), "enum int8");
        assert_eq!(kind.enum_list(), "kA = 1, kB = 2");
        // A plain field has no fields inside it.
        assert_eq!(info(&["kind", "x"]), None);
        assert_eq!(info(&[]), None);
    }

    #[test]
    fn fields_inside_struct_arrays() {
        let mut db = StructDatabase::new();
        db.add("Translation2d", "double x;double y").unwrap();
        db.add("Path", "Translation2d points[2]; double speed")
            .unwrap();
        let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A Translation2d[] topic: item 1's y.
        let fleet: Vec<u8> = [1.0f64, 2.0, 3.0, 4.0]
            .iter()
            .flat_map(|d| d.to_le_bytes())
            .collect();
        let y1 = field_value(&db, "Translation2d", &fleet, &path(&["[1]", "y"]));
        assert_eq!(y1, Some(Value::Double(4.0)));
        assert_eq!(
            field_value(&db, "Translation2d", &fleet, &path(&["[2]", "y"])),
            None
        );
        // An array of structs inside a struct: points[1].x.
        let p: Vec<u8> = [10.0f64, 11.0, 12.0, 13.0, 5.0]
            .iter()
            .flat_map(|d| d.to_le_bytes())
            .collect();
        let x1 = field_value(&db, "Path", &p, &path(&["points", "[1]", "x"]));
        assert_eq!(x1, Some(Value::Double(12.0)));
        assert_eq!(
            field_value(&db, "Path", &p, &path(&["speed"])),
            Some(Value::Double(5.0))
        );
        // A step that isn't an index where one's needed fails cleanly.
        assert_eq!(field_value(&db, "Path", &p, &path(&["points", "x"])), None);
    }
}
