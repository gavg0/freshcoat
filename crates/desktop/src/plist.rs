use std::{collections::BTreeMap, path::Path};

use objc2::{Message, rc::Retained, runtime::AnyObject};
use objc2_core_foundation::{CFBoolean, CFGetTypeID, CFType, ConcreteType};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSDictionary, NSMutableDictionary, NSNumber, NSPropertyListFormat, NSPropertyListMutabilityOptions,
    NSPropertyListSerialization, NSString,
};

pub(crate) type Dict = BTreeMap<String, Value>;

/// What macOS keeps in property lists, preferences and its Space dictionaries, as plain Rust values.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Bool(bool),
    Int(i64),
    Real(f64),
    Text(String),
    Data(Vec<u8>),
    /// Seconds since 1970.
    Date(f64),
    List(Vec<Value>),
    Dict(Dict),
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        if let Value::Text(text) = self { Some(text) } else { None }
    }

    /// Any number, a true or false included, as `NSNumber` has it.
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(number) => Some(*number),
            Value::Real(number) => Some(*number as i64),
            Value::Bool(yes) => Some(i64::from(*yes)),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self {
            Value::Bool(yes) => Some(*yes),
            Value::Int(number) => Some(*number != 0),
            _ => None,
        }
    }

    pub fn data(&self) -> Option<&[u8]> {
        if let Value::Data(data) = self { Some(data) } else { None }
    }

    pub fn list(&self) -> Option<&[Value]> {
        if let Value::List(list) = self { Some(list) } else { None }
    }

    pub fn dict(&self) -> Option<&Dict> {
        if let Value::Dict(dict) = self { Some(dict) } else { None }
    }

    /// Anything a property list can't hold is left out.
    pub fn from_object(object: &AnyObject) -> Option<Value> {
        if let Some(text) = object.downcast_ref::<NSString>() {
            return Some(Value::Text(text.to_string()));
        }
        if let Some(number) = object.downcast_ref::<NSNumber>() {
            return Some(Self::from_number(number));
        }
        if let Some(data) = object.downcast_ref::<NSData>() {
            return Some(Value::Data(data.to_vec()));
        }
        if let Some(date) = object.downcast_ref::<NSDate>() {
            return Some(Value::Date(date.timeIntervalSince1970()));
        }
        if let Some(list) = object.downcast_ref::<NSArray>() {
            return Some(Value::List(list.iter().filter_map(|item| Self::from_object(&item)).collect()));
        }
        object.downcast_ref::<NSDictionary>().map(|dict| Value::Dict(dict_from(dict)))
    }

    fn from_number(number: &NSNumber) -> Value {
        // SAFETY: NSNumber is toll-free bridged to a CF type.
        let bridged = unsafe { &*(number as *const NSNumber).cast::<CFType>() };
        if CFGetTypeID(Some(bridged)) == CFBoolean::type_id() {
            return Value::Bool(number.boolValue());
        }
        // SAFETY: objCType is a valid C string for as long as the number lives.
        let kind = unsafe { std::ffi::CStr::from_ptr(number.objCType().as_ptr()) }.to_bytes();
        if matches!(kind, b"f" | b"d") { Value::Real(number.doubleValue()) } else { Value::Int(number.longLongValue()) }
    }

    pub fn to_object(&self) -> Retained<AnyObject> {
        match self {
            Value::Bool(yes) => any(NSNumber::numberWithBool(*yes)),
            Value::Int(number) => any(NSNumber::numberWithLongLong(*number)),
            Value::Real(number) => any(NSNumber::numberWithDouble(*number)),
            Value::Text(text) => any(NSString::from_str(text)),
            Value::Data(data) => any(NSData::with_bytes(data)),
            Value::Date(seconds) => any(NSDate::dateWithTimeIntervalSince1970(*seconds)),
            Value::List(list) => any(NSArray::from_retained_slice(&list.iter().map(Value::to_object).collect::<Vec<_>>())),
            Value::Dict(dict) => any(dict_to(dict)),
        }
    }
}

fn any<T: Message>(object: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every Objective-C object is an AnyObject.
    unsafe { Retained::cast_unchecked(object) }
}

pub(crate) fn dict_from(dict: &NSDictionary) -> Dict {
    // SAFETY: only read, and every key and value is checked before it is used.
    let dict = unsafe { &*(dict as *const NSDictionary).cast::<NSDictionary<AnyObject, AnyObject>>() };
    let (keys, values) = dict.to_vecs();
    keys.iter()
        .zip(values)
        .filter_map(|(key, value)| Some((key.downcast_ref::<NSString>()?.to_string(), Value::from_object(&value)?)))
        .collect()
}

pub(crate) fn dict_to(dict: &Dict) -> Retained<NSDictionary<NSString, AnyObject>> {
    let made = NSMutableDictionary::<NSString, AnyObject>::new();
    for (key, value) in dict {
        made.insert(&*NSString::from_str(key), &*value.to_object());
    }
    Retained::into_super(made)
}

/// A dictionary with typed keys and values as one without. Only for reading.
pub(crate) fn plain<K: Message, V: Message>(dict: &NSDictionary<K, V>) -> &NSDictionary {
    // SAFETY: the type parameters only say what is inside, and `dict_from` checks that itself.
    unsafe { &*(&raw const *dict).cast() }
}

/// None for anything that isn't a property list.
pub(crate) fn parse(data: &[u8]) -> Option<Value> {
    Some(parse_with_format(data)?.0)
}

/// And whether it is written as XML or binary, for `data`.
pub(crate) fn parse_with_format(data: &[u8]) -> Option<(Value, NSPropertyListFormat)> {
    let mut format = NSPropertyListFormat::XMLFormat_v1_0;
    // SAFETY: the format is an out pointer to one that lives longer than the call.
    let object = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            &NSData::with_bytes(data),
            NSPropertyListMutabilityOptions::Immutable,
            &mut format,
        )
    };
    Some((Value::from_object(&*object.ok()?)?, format))
}

/// The dictionary as a file. None for a format macOS only reads.
pub(crate) fn data(dict: &Dict, format: NSPropertyListFormat) -> Option<Vec<u8>> {
    // SAFETY: a dictionary holds only property list types.
    let data = unsafe { NSPropertyListSerialization::dataWithPropertyList_format_options_error(&dict_to(dict), format, 0) };
    Some(data.ok()?.to_vec())
}

pub(crate) fn read(file: &Path) -> Option<Value> {
    parse(&std::fs::read(file).ok()?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn dict<const N: usize>(entries: [(&str, Value); N]) -> Dict {
        entries.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
    }

    pub(crate) fn text(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    pub(crate) fn written(dict: &Dict) -> Vec<u8> {
        data(dict, NSPropertyListFormat::XMLFormat_v1_0).expect("a property list")
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        let all = dict([
            ("yes", Value::Bool(true)),
            ("one", Value::Int(1)),
            ("half", Value::Real(0.5)),
            ("name", text("Größe")),
            ("bytes", Value::Data(vec![1, 2, 3])),
            ("when", Value::Date(1_798_039_620.0)),
            ("list", Value::List(vec![Value::Int(-4), text("b")])),
            ("inside", Value::Dict(dict([("deep", Value::Bool(false))]))),
        ]);
        let made = dict_to(&all);
        // SAFETY: the same dictionary with its keys' type forgotten.
        assert_eq!(dict_from(unsafe { made.cast_unchecked() }), all);
        assert_eq!(parse(&written(&all)), Some(Value::Dict(all)));
        assert_eq!(parse(b"{ half"), None);
    }
}
