use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields, Lit, Meta, NestedMeta};

// Keep the new rule separate from the legacy column parser.
fn blank_rule(
    attrs: &[syn::Attribute],
    is_string: bool,
    is_relation: bool,
) -> syn::Result<(bool, Option<String>)> {
    use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

    let mut flags: Vec<(Span, bool)> = Vec::new();
    let mut messages: Vec<(Span, String)> = Vec::new();
    let mut bad_flag = None;
    let mut bad_message = None;
    let mut first = None;
    for attr in attrs.iter().filter(|a| a.path.is_ident("column")) {
        let items = match attr.parse_meta() {
            Ok(Meta::List(list)) => list.nested.into_iter().map(|item| (quote! { #item }, Some(item))).collect::<Vec<_>>(),
            Ok(_) => continue,
            Err(_) => {
                // Recover definitely delimited new items only; legacy parsing is unchanged.
                let mut outer = attr.tokens.clone().into_iter();
                let group = match (outer.next(), outer.next()) {
                    (Some(TokenTree::Group(g)), None) if g.delimiter() == Delimiter::Parenthesis => g,
                    _ => continue,
                };
                let mut items = Vec::new();
                let mut item = TokenStream::new();
                // Keep proven segments; angles and ungrouped pipes make later commas uncertain.
                let mut ambiguous = false;
                for token in group.stream() {
                    if matches!(&token, TokenTree::Punct(p) if matches!(p.as_char(), '<' | '>' | '|')) {
                        // Only a definite exact assignment with an already invalid RHS
                        // may survive this boundary. Never interpret the uncertain suffix.
                        let mut prefix = item.clone().into_iter();
                        if let (Some(TokenTree::Ident(name)), Some(TokenTree::Punct(eq)), Some(rhs)) =
                            (prefix.next(), prefix.next(), prefix.next())
                        {
                            let name = name.to_string();
                            if eq.as_char() == '=' && !(eq.spacing() == proc_macro2::Spacing::Joint && matches!(&rhs, TokenTree::Punct(p) if matches!(p.as_char(), '=' | '>')))
                                && (name == "not_blank" || name == "error_not_blank")
                            {
                                let rhs: TokenStream = std::iter::once(rhs).collect();
                                let valid = match syn::parse2::<Lit>(rhs) {
                                    Ok(Lit::Bool(_)) => name == "not_blank",
                                    Ok(Lit::Str(_)) => name == "error_not_blank",
                                    _ => false,
                                };
                                if !valid {
                                    items.push((item.clone(), None));
                                }
                            }
                        }
                        ambiguous = true;
                        break;
                    }
                    if matches!(&token, TokenTree::Punct(p) if p.as_char() == ',') {
                        let parsed = syn::parse2::<NestedMeta>(item.clone()).ok();
                        items.push((std::mem::replace(&mut item, TokenStream::new()), parsed));
                    } else {
                        item.extend(std::iter::once(token));
                    }
                }
                if !ambiguous {
                    let parsed = syn::parse2::<NestedMeta>(item.clone()).ok();
                    items.push((item, parsed));
                }
                items
            }
        };
        for (tokens, parsed) in items {
            let mut tokens = tokens.into_iter();
            let ident = match tokens.next() {
                Some(TokenTree::Ident(ident)) => ident,
                _ => continue,
            };
            let name = ident.to_string();
            if name != "not_blank" && name != "error_not_blank" {
                continue;
            }
            // A qualified path is not an exact new item, even in a malformed list.
            if matches!(tokens.next(), Some(TokenTree::Punct(p)) if p.as_char() == ':' && p.spacing() == proc_macro2::Spacing::Joint)
                && matches!(tokens.next(), Some(TokenTree::Punct(p)) if p.as_char() == ':')
            {
                continue;
            }
            let span = ident.span();
            let meta = match parsed.as_ref() {
                Some(NestedMeta::Meta(meta)) => Some(meta),
                _ => None,
            };
            if name == "not_blank" {
                let value = match meta {
                    Some(Meta::Path(p)) if p.is_ident("not_blank") => Some(true),
                    Some(Meta::NameValue(nv)) if nv.path.is_ident("not_blank") => {
                        match &nv.lit { Lit::Bool(b) => Some(b.value), _ => None }
                    }
                    _ => None,
                };
                match value {
                    Some(value) => {
                        first.get_or_insert(span);
                        flags.push((span, value));
                    }
                    None => { bad_flag.get_or_insert(span); }
                }
            } else {
                let value = match meta {
                    Some(Meta::NameValue(nv)) if nv.path.is_ident("error_not_blank") => {
                        match &nv.lit { Lit::Str(s) => Some(s.value()), _ => None }
                    }
                    _ => None,
                };
                match value {
                    Some(value) => {
                        first.get_or_insert(span);
                        messages.push((span, value));
                    }
                    None => { bad_message.get_or_insert(span); }
                }
            }
        }
    }
    let error = |span, message| Err(syn::Error::new(span, message));
    if let Some(span) = bad_flag {
        return error(span, "not_blank requires a bare flag or boolean literal");
    }
    if let Some(span) = bad_message {
        return error(span, "error_not_blank requires a string literal");
    }
    if flags.len() > 1 {
        return error(flags[1].0, "duplicate not_blank");
    }
    if messages.len() > 1 {
        return error(messages[1].0, "duplicate error_not_blank");
    }
    if let Some(span) = first {
        if is_relation {
            return error(span, "not_blank and error_not_blank are not supported on relation fields");
        }
        if !is_string {
            return error(span, "not_blank and error_not_blank require a recognized string field");
        }
        if !messages.is_empty() && !flags.first().map_or(false, |(_, value)| *value) {
            return error(span, "error_not_blank requires not_blank=true");
        }
    }
    Ok((flags.first().map_or(false, |(_, value)| *value), messages.pop().map(|(_, value)| value)))
}

// VAL-001-05a: exact, opt-in membership; do not recover malformed legacy attributes.
fn one_of_string_type(ty: &syn::Type) -> bool {
    use syn::{GenericArgument, PathArguments, Type};
    fn direct_string(ty: &Type) -> bool {
        matches!(ty, Type::Path(p) if p.qself.is_none() && p.path.is_ident("String"))
    }
    if direct_string(ty) { return true; }
    let Type::Path(p) = ty else { return false };
    if p.qself.is_some() || p.path.leading_colon.is_some() || p.path.segments.len() != 1 {
        return false;
    }
    let segment = &p.path.segments[0];
    if segment.ident != "Option" { return false; }
    let PathArguments::AngleBracketed(args) = &segment.arguments else { return false };
    args.colon2_token.is_none() && args.args.len() == 1
        && matches!(args.args.first(), Some(GenericArgument::Type(inner)) if direct_string(inner))
}

fn one_of_rule(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
) -> syn::Result<Option<(Vec<String>, Option<String>)>> {
    use proc_macro2::Span;
    let mut lists: Vec<(usize, Span, Vec<syn::LitStr>)> = Vec::new();
    let mut messages: Vec<(usize, Span, String)> = Vec::new();
    let mut bad_list: Option<syn::Error> = None;
    let mut bad_message: Option<syn::Error> = None;
    let mut first = None;
    let mut ordinal = 0usize;
    for attr in attrs.iter().filter(|a| a.path.is_ident("column")) {
        let Ok(Meta::List(list)) = attr.parse_meta() else { continue };
        for item in list.nested {
            let NestedMeta::Meta(meta) = item else { continue };
            let path = match &meta {
                Meta::Path(path) => path,
                Meta::List(list) => &list.path,
                Meta::NameValue(nv) => &nv.path,
            };
            if !path.is_ident("one_of") && !path.is_ident("error_one_of") { continue; }
            let span = path.segments[0].ident.span();
            first.get_or_insert(span);
            ordinal += 1;
            if path.is_ident("one_of") {
                match meta {
                    Meta::List(list) => {
                        let mut members = Vec::new();
                        for member in list.nested {
                            match member {
                                NestedMeta::Lit(Lit::Str(s)) if s.suffix().is_empty() => members.push(s),
                                other => {
                                    if bad_list.is_none() {
                                        bad_list = Some(syn::Error::new_spanned(other,
                                            "one_of requires a list of string literals"));
                                    }
                                }
                            }
                        }
                        lists.push((ordinal, span, members));
                    }
                    _ => {
                        if bad_list.is_none() {
                            bad_list = Some(syn::Error::new(span,
                                "one_of requires a list of string literals"));
                        }
                    }
                }
            } else {
                match meta {
                    Meta::NameValue(nv) => match nv.lit {
                        Lit::Str(s) if s.suffix().is_empty() => messages.push((ordinal, span, s.value())),
                        _ => {
                            if bad_message.is_none() {
                                bad_message = Some(syn::Error::new(span,
                                    "error_one_of requires a string literal"));
                            }
                        }
                    },
                    _ => {
                        if bad_message.is_none() {
                            bad_message = Some(syn::Error::new(span,
                                "error_one_of requires a string literal"));
                        }
                    }
                }
            }
        }
    }
    if let Some(error) = bad_list { return Err(error); }
    if let Some(error) = bad_message { return Err(error); }
    if let Some((_, span, message)) = [
        lists.get(1).map(|(i, s, _)| (*i, *s, "duplicate one_of")),
        messages.get(1).map(|(i, s, _)| (*i, *s, "duplicate error_one_of")),
    ].into_iter().flatten().min_by_key(|(i, _, _)| *i) {
        return Err(syn::Error::new(span, message));
    }
    let list = lists.pop();
    let mut values = Vec::new();
    if let Some((_, span, members)) = list.as_ref() {
        if members.is_empty() {
            return Err(syn::Error::new(*span, "one_of requires at least one member"));
        }
        if members.len() > 64 {
            return Err(syn::Error::new_spanned(&members[64], "one_of supports at most 64 members"));
        }
        for member in members {
            let value = member.value();
            if value.len() > 256 {
                return Err(syn::Error::new_spanned(member, "one_of member exceeds 256 UTF-8 bytes"));
            }
            values.push(value);
        }
        for (index, value) in values.iter().enumerate() {
            if values[..index].contains(value) {
                return Err(syn::Error::new_spanned(&members[index], "duplicate one_of member"));
            }
        }
    }
    let Some(span) = first else { return Ok(None) };
    if is_relation {
        return Err(syn::Error::new(span, "one_of and error_one_of are not supported on relation fields"));
    }
    if !one_of_string_type(ty) {
        return Err(syn::Error::new(span, "one_of and error_one_of require String or Option<String>"));
    }
    if list.is_none() {
        return Err(syn::Error::new(span, "error_one_of requires one_of"));
    }
    Ok(Some((values, messages.pop().map(|(_, _, message)| message))))
}

// VAL-001-05b: literal string predicates, independent of all earlier parsers.
const STRING_RULE_NAMES: [&str; 6] = [
    "starts_with", "ends_with", "contains",
    "error_starts_with", "error_ends_with", "error_contains",
];

type StringRuleItem = (usize, proc_macro2::Span, Option<syn::LitStr>);

fn string_rule_item(item: NestedMeta) -> Option<StringRuleItem> {
    let NestedMeta::Meta(meta) = item else { return None };
    let path = match &meta {
        Meta::Path(path) => path,
        Meta::List(list) => &list.path,
        Meta::NameValue(nv) => &nv.path,
    };
    let ident = path.get_ident()?;
    let name = ident.to_string();
    let index = STRING_RULE_NAMES.iter().position(|candidate| *candidate == name.as_str())?;
    let span = ident.span();
    let literal = match meta {
        Meta::NameValue(nv) => match nv.lit {
            Lit::Str(s) if s.suffix().is_empty() => Some(s),
            _ => None,
        },
        _ => None,
    };
    Some((index, span, literal))
}

fn malformed_string_rule_item(tokens: proc_macro2::TokenStream) -> Option<StringRuleItem> {
    use proc_macro2::TokenTree;
    if let Ok(item) = syn::parse2::<NestedMeta>(tokens.clone()) {
        // Do not enable a valid rule from an otherwise malformed attribute.
        return string_rule_item(item).filter(|(_, _, literal)| literal.is_none());
    }
    let mut tokens = tokens.into_iter();
    let Some(TokenTree::Ident(ident)) = tokens.next() else { return None };
    let name = ident.to_string();
    let index = STRING_RULE_NAMES.iter().position(|candidate| *candidate == name.as_str())?;
    // Never attribute a qualified path (or uncertain colon prefix).
    if matches!(tokens.next(), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        return None;
    }
    Some((index, ident.span(), None))
}

fn string_rules(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
) -> syn::Result<[Option<(String, Option<String>)>; 3]> {
    use proc_macro2::{Delimiter, TokenStream, TokenTree};
    let mut items = Vec::new();
    for attr in attrs.iter().filter(|a| a.path.is_ident("column")) {
        if let Ok(Meta::List(list)) = attr.parse_meta() {
            items.extend(list.nested.into_iter().filter_map(string_rule_item));
        } else if attr.parse_meta().is_err() {
            // Only definitely delimited invalid items; no recovery of valid
            // rules and no attribution beyond an ambiguous top-level boundary.
            let mut outer = attr.tokens.clone().into_iter();
            let group = match (outer.next(), outer.next()) {
                (Some(TokenTree::Group(g)), None) if g.delimiter() == Delimiter::Parenthesis => g,
                _ => continue,
            };
            let mut item = TokenStream::new();
            let mut ambiguous = false;
            for token in group.stream() {
                if matches!(&token, TokenTree::Punct(p) if matches!(p.as_char(), '<' | '>' | '|')) {
                    ambiguous = true;
                    break;
                }
                if matches!(&token, TokenTree::Punct(p) if p.as_char() == ',') {
                    items.extend(malformed_string_rule_item(std::mem::take(&mut item)));
                } else {
                    item.extend(std::iter::once(token));
                }
            }
            if !ambiguous {
                items.extend(malformed_string_rule_item(item));
            }
        }
    }

    // Exactly one primary diagnostic for this field, in contract priority.
    for message in [false, true] {
        if let Some((index, span, _)) = items.iter().find(|(i, _, lit)|
            (*i >= 3) == message && lit.is_none())
        {
            return Err(syn::Error::new(*span,
                format!("{} requires a string literal", STRING_RULE_NAMES[*index])));
        }
    }
    let mut seen = [false; 6];
    for (index, span, _) in &items {
        if seen[*index] {
            return Err(syn::Error::new(*span, format!("duplicate {}", STRING_RULE_NAMES[*index])));
        }
        seen[*index] = true;
    }
    for (index, _, literal) in &items {
        if *index < 3 {
            let literal = literal.as_ref().expect("shape checked");
            if literal.value().len() > 256 {
                return Err(syn::Error::new_spanned(literal,
                    format!("{} literal exceeds 256 UTF-8 bytes", STRING_RULE_NAMES[*index])));
            }
        }
    }
    if let Some((index, span, _)) = items.first() {
        let rule = *index % 3;
        let pair = format!("{} and {}", STRING_RULE_NAMES[rule], STRING_RULE_NAMES[rule + 3]);
        if is_relation {
            return Err(syn::Error::new(*span, format!("{} are not supported on relation fields", pair)));
        }
        if !one_of_string_type(ty) {
            return Err(syn::Error::new(*span, format!("{} require String or Option<String>", pair)));
        }
    }
    for (index, span, _) in &items {
        if *index >= 3 && !seen[*index - 3] {
            return Err(syn::Error::new(*span,
                format!("{} requires {}", STRING_RULE_NAMES[*index], STRING_RULE_NAMES[*index - 3])));
        }
    }
    let mut values: [Option<String>; 6] = Default::default();
    for (index, _, literal) in items {
        values[index] = literal.map(|s| s.value());
    }
    Ok(std::array::from_fn(|i| values[i].take().map(|needle| (needle, values[i + 3].take()))))
}

// VAL-001-07a: resolve the trigger by Rust field name before emitting validation.
// Keep recognition separate from the legacy column parser and existing rules.
struct ConditionalField {
    ident: syn::Ident,
    is_relation: bool,
    is_bool: bool,
    comparison_type: Option<(ValidationKind, bool)>,
}

type LiteralRuleItem = (usize, proc_macro2::Span, Option<syn::LitStr>);

// Shared by the opt-in literal rules; legacy parsing remains independent.
fn literal_rule_key(ident: &syn::Ident, keys: &[&str]) -> Option<usize> {
    let name = ident.to_string();
    keys.iter().position(|key| *key == name.as_str())
}

fn literal_rule_item(item: NestedMeta, keys: &[&str]) -> Option<LiteralRuleItem> {
    let NestedMeta::Meta(meta) = item else { return None };
    let path = match &meta {
        Meta::Path(path) => path,
        Meta::List(list) => &list.path,
        Meta::NameValue(nv) => &nv.path,
    };
    let ident = path.get_ident()?;
    let message = literal_rule_key(ident, keys)?;
    let span = ident.span();
    let literal = match meta {
        Meta::NameValue(nv) => match nv.lit {
            Lit::Str(s) if s.suffix().is_empty() => Some(s),
            _ => None,
        },
        _ => None,
    };
    Some((message, span, literal))
}

fn malformed_literal_rule_item(tokens: proc_macro2::TokenStream, keys: &[&str]) -> Option<LiteralRuleItem> {
    use proc_macro2::TokenTree;
    if let Ok(item) = syn::parse2::<NestedMeta>(tokens.clone()) {
        // Do not enable a valid rule from an otherwise malformed attribute.
        return literal_rule_item(item, keys).filter(|(_, _, literal)| literal.is_none());
    }
    let mut tokens = tokens.into_iter();
    let Some(TokenTree::Ident(ident)) = tokens.next() else { return None };
    let message = literal_rule_key(&ident, keys)?;
    if matches!(tokens.next(), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        return None;
    }
    Some((message, ident.span(), None))
}

type LiteralRule = (proc_macro2::Span, syn::LitStr, Option<(proc_macro2::Span, syn::LitStr)>);

fn literal_rules(
    attrs: &[syn::Attribute],
    keys: &[&str],
) -> syn::Result<Vec<Option<LiteralRule>>> {
    use proc_macro2::{Delimiter, TokenStream, TokenTree};
    let mut items = Vec::new();
    for attr in attrs.iter().filter(|a| a.path.is_ident("column")) {
        match attr.parse_meta() {
            Ok(Meta::List(list)) => items.extend(list.nested.into_iter().filter_map(|item| literal_rule_item(item, keys))),
            Ok(_) => {}
            Err(_) => {
                let mut outer = attr.tokens.clone().into_iter();
                let group = match (outer.next(), outer.next()) {
                    (Some(TokenTree::Group(g)), None) if g.delimiter() == Delimiter::Parenthesis => g,
                    _ => continue,
                };
                let mut item = TokenStream::new();
                let mut ambiguous = false;
                for token in group.stream() {
                    if matches!(&token, TokenTree::Punct(p) if matches!(p.as_char(), '<' | '>' | '|')) {
                        // A direct key followed by '=' is already a definite literal-rule
                        // assignment, even if its RHS becomes ambiguous here.
                        let mut prefix = item.clone().into_iter();
                        if let (Some(TokenTree::Ident(ident)), Some(TokenTree::Punct(eq))) =
                            (prefix.next(), prefix.next())
                        {
                            if eq.as_char() == '=' {
                                if let Some(message) = literal_rule_key(&ident, keys) {
                                    items.push((message, ident.span(), None));
                                }
                            }
                        }
                        // Do not scan beyond an uncertain top-level boundary.
                        ambiguous = true;
                        break;
                    }
                    if matches!(&token, TokenTree::Punct(p) if p.as_char() == ',') {
                        items.extend(malformed_literal_rule_item(std::mem::take(&mut item), keys));
                    } else {
                        item.extend(std::iter::once(token));
                    }
                }
                if !ambiguous {
                    items.extend(malformed_literal_rule_item(item, keys));
                }
            }
        }
    }

    // Rule shapes in declared order, then message shapes, duplicates in
    // source order, then orphan messages in declared operator order.
    for (index, key) in keys.iter().enumerate() {
        if let Some((_, span, _)) = items.iter().find(|(i, _, lit)| *i == index && lit.is_none()) {
            return Err(syn::Error::new(*span, format!("{} requires a string literal", key)));
        }
    }
    let mut slots = vec![None; keys.len()];
    for (index, span, literal) in items {
        if slots[index].is_some() {
            return Err(syn::Error::new(span, format!("duplicate {}", keys[index])));
        }
        slots[index] = Some((span, literal.expect("shape checked")));
    }
    let count = keys.len() / 2;
    let mut rules = Vec::with_capacity(count);
    for index in 0..count {
        let message = slots[index + count].take();
        let rule = slots[index].take();
        if let Some((span, literal)) = rule {
            rules.push(Some((span, literal, message)));
        } else if let Some((span, _)) = message {
            return Err(syn::Error::new(span, format!("{} requires {}", keys[index + count], keys[index])));
        } else {
            rules.push(None);
        }
    }
    Ok(rules)
}

fn literal_rule(attrs: &[syn::Attribute], keys: [&str; 2]) -> syn::Result<Option<LiteralRule>> {
    Ok(literal_rules(attrs, &keys)?.pop().expect("one rule pair"))
}

fn resolve_validation_field<'a>(
    key: &str,
    span: proc_macro2::Span,
    literal: &syn::LitStr,
    own: &syn::Ident,
    fields: &'a [ConditionalField],
) -> syn::Result<&'a ConditionalField> {
    let name = literal.value();
    let simple = matches!(syn::parse_str::<syn::Ident>(&name),
        Ok(parsed) if parsed.to_string() == name && name != "_" && !name.starts_with("r#"));
    if !simple {
        return Err(syn::Error::new(span, format!("{} requires an unqualified Rust field name", key)));
    }
    if own.to_string() == name {
        return Err(syn::Error::new(span, format!("{} cannot reference its own field", key)));
    }
    let Some(trigger) = fields.iter().find(|candidate| candidate.ident == name.as_str()) else {
        return Err(syn::Error::new(span, format!("{} references an unknown field", key)));
    };
    if trigger.is_relation {
        return Err(syn::Error::new(span, format!("{} cannot reference a relation field", key)));
    }
    Ok(trigger)
}

fn conditional_rule(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
    own: &syn::Ident,
    fields: &[ConditionalField],
) -> syn::Result<Option<(syn::Ident, Option<String>)>> {
    let Some((span, literal, message)) = literal_rule(attrs, ["required_when", "error_required_when"])? else {
        return Ok(None);
    };
    if is_relation {
        return Err(syn::Error::new(span, "required_when is not supported on relation fields"));
    }
    if !one_of_string_type(ty) {
        return Err(syn::Error::new(span, "required_when requires String or Option<String>"));
    }

    let trigger = resolve_validation_field("required_when", span, &literal, own, fields)?;
    if !trigger.is_bool {
        return Err(syn::Error::new(span, "required_when trigger requires bool"));
    }
    Ok(Some((trigger.ident.clone(), message.map(|(_, value)| value.value()))))
}

// VAL-001-08a: independently recognize a named synchronous callback.
fn custom_rule(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
) -> syn::Result<Option<(syn::Path, Option<String>)>> {
    let Some((span, literal, message)) = literal_rule(attrs, ["custom", "error_custom"])? else {
        return Ok(None);
    };
    if is_relation {
        return Err(syn::Error::new(span, "custom is not supported on relation fields"));
    }
    if !custom_type(ty) {
        return Err(syn::Error::new(span, "custom requires String, i32, i64, bool or their direct Option forms"));
    }

    let name = literal.value();
    let parsed = syn::parse_str::<syn::Path>(&name);
    let Ok(mut path) = parsed else {
        return Err(syn::Error::new(span, "custom requires a named function path"));
    };
    let names: Vec<_> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    if path.leading_colon.is_some() || names.is_empty() || names.join("::") != name
        || names.iter().any(|n| n == "_" || n.starts_with("r#"))
        || path.segments.iter().any(|s| !matches!(&s.arguments, syn::PathArguments::None)) {
        return Err(syn::Error::new(span, "custom requires a named function path"));
    }
    // Locate Rust's typed assignment diagnostic at the attribute key where possible.
    for segment in path.segments.iter_mut() {
        segment.ident.set_span(span);
    }
    Ok(Some((path, message.map(|(_, value)| value.value()))))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ValidationKind { String, I32, I64, Bool }

fn validation_type(ty: &syn::Type) -> Option<(ValidationKind, bool)> {
    use syn::{GenericArgument, PathArguments, Type};
    fn direct(ty: &Type) -> Option<ValidationKind> {
        let Type::Path(p) = ty else { return None };
        if p.qself.is_some() || p.path.leading_colon.is_some() || p.path.segments.len() != 1 {
            return None;
        }
        let s = &p.path.segments[0];
        if !matches!(&s.arguments, PathArguments::None) { return None; }
        match s.ident.to_string().as_str() {
            "String" => Some(ValidationKind::String),
            "i32" => Some(ValidationKind::I32),
            "i64" => Some(ValidationKind::I64),
            "bool" => Some(ValidationKind::Bool),
            _ => None,
        }
    }
    if let Some(kind) = direct(ty) { return Some((kind, false)); }
    let Type::Path(p) = ty else { return None };
    if p.qself.is_some() || p.path.leading_colon.is_some() || p.path.segments.len() != 1 { return None; }
    let s = &p.path.segments[0];
    if s.ident != "Option" { return None; }
    let PathArguments::AngleBracketed(args) = &s.arguments else { return None };
    if args.args.len() != 1 { return None; }
    match args.args.first()? {
        GenericArgument::Type(inner) => direct(inner).map(|kind| (kind, true)),
        _ => None,
    }
}

fn custom_type(ty: &syn::Type) -> bool {
    validation_type(ty).is_some()
}

// VAL-001-06a: explicit same-struct comparisons. Only literal field names.
const COMPARISON_KEYS: [&str; 12] = [
    "greater_than_field", "greater_than_or_equal_field",
    "less_than_field", "less_than_or_equal_field", "equal_to_field", "not_equal_to_field",
    "error_greater_than_field", "error_greater_than_or_equal_field",
    "error_less_than_field", "error_less_than_or_equal_field",
    "error_equal_to_field", "error_not_equal_to_field",
];

struct ComparisonRule {
    operator: usize,
    rhs: syn::Ident,
    rhs_optional: bool,
    message: Option<String>,
}

fn comparison_kind(ty: Option<(ValidationKind, bool)>, index: usize) -> Option<(ValidationKind, bool)> {
    ty.filter(|(kind, _)| index >= 4 || matches!(*kind, ValidationKind::I32 | ValidationKind::I64))
}

fn comparison_rules(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
    own: &syn::Ident,
    fields: &[ConditionalField],
) -> syn::Result<Vec<ComparisonRule>> {
    let mut comparisons = Vec::new();
    for (index, rule) in literal_rules(attrs, &COMPARISON_KEYS)?.into_iter().enumerate() {
        let Some((span, literal, message)) = rule else { continue };
        let key = COMPARISON_KEYS[index];
        if is_relation {
            return Err(syn::Error::new(span, format!("{} is not supported on relation fields", key)));
        }
        let Some((lhs_kind, _)) = comparison_kind(validation_type(ty), index) else {
            return Err(syn::Error::new(span, format!("{} requires supported field types", key)));
        };
        let rhs = resolve_validation_field(key, span, &literal, own, fields)?;
        let Some((rhs_kind, rhs_optional)) = comparison_kind(rhs.comparison_type, index) else {
            return Err(syn::Error::new(span, format!("{} requires supported field types", key)));
        };
        if lhs_kind != rhs_kind {
            return Err(syn::Error::new(span, format!("{} requires matching inner field types", key)));
        }
        comparisons.push(ComparisonRule {
            operator: index, rhs: rhs.ident.clone(), rhs_optional,
            message: message.map(|(_, value)| value.value()),
        });
    }
    Ok(comparisons)
}

fn comparison_check(rule: &ComparisonRule, lhs_name: &str) -> proc_macro2::TokenStream {
    let rhs = &rule.rhs;
    let (predicate, phrase) = match rule.operator {
        0 => (quote! { value > rhs }, "must be greater than field"),
        1 => (quote! { value >= rhs }, "must be greater than or equal to field"),
        2 => (quote! { value < rhs }, "must be less than field"),
        3 => (quote! { value <= rhs }, "must be less than or equal to field"),
        4 => (quote! { value == rhs }, "must be equal to field"),
        _ => (quote! { value != rhs }, "must not be equal to field"),
    };
    let message = rule.message.clone().unwrap_or_else(|| format!("{} {} {}", lhs_name, phrase, rhs));
    let check = quote! { if !(#predicate) { errors.push(#message.to_string()); } };
    if rule.rhs_optional {
        quote! { if let Some(rhs) = &self.#rhs { #check } }
    } else {
        quote! {{ let rhs = &self.#rhs; #check }}
    }
}

// VAL-001-03a: independent numeric parser; legacy/blank parser stays unchanged.
const BOUND_NAMES: [&str; 4] = [
    "greater_than", "greater_than_or_equal", "less_than", "less_than_or_equal",
];

fn numeric_domain(ty: &syn::Type) -> Option<(i128, i128)> {
    use syn::{GenericArgument, PathArguments, Type};
    fn primitive(ty: &Type) -> Option<(i128, i128)> {
        let Type::Path(p) = ty else { return None };
        if p.qself.is_some() || p.path.leading_colon.is_some() || p.path.segments.len() != 1 {
            return None;
        }
        let segment = &p.path.segments[0];
        if !matches!(&segment.arguments, PathArguments::None) { return None; }
        if segment.ident == "i32" { Some((i32::MIN as i128, i32::MAX as i128)) }
        else if segment.ident == "i64" { Some((i64::MIN as i128, i64::MAX as i128)) }
        else { None }
    }
    if let Some(domain) = primitive(ty) { return Some(domain); }
    let Type::Path(p) = ty else { return None };
    if p.qself.is_some() || p.path.leading_colon.is_some() || p.path.segments.len() != 1 {
        return None;
    }
    let segment = &p.path.segments[0];
    if segment.ident != "Option" { return None; }
    let PathArguments::AngleBracketed(args) = &segment.arguments else { return None };
    if args.args.len() != 1 { return None; }
    match args.args.first()? {
        GenericArgument::Type(inner) => primitive(inner),
        _ => None,
    }
}

#[derive(Clone)]
enum NumericArgument {
    Bound(Option<i128>), // None means syntactically valid magnitude outside i128.
    Message(String),
    Invalid,
}

#[derive(Clone)]
struct NumericItem {
    index: usize,
    message: bool,
    span: proc_macro2::Span,
    order: usize,
    argument: NumericArgument,
}

fn numeric_name(name: &str) -> Option<(usize, bool)> {
    let (name, message) = match name.strip_prefix("error_") {
        Some(name) => (name, true),
        None => (name, false),
    };
    BOUND_NAMES.iter().position(|v| *v == name).map(|index| (index, message))
}

fn numeric_literal(token: &proc_macro2::TokenTree, message: bool) -> NumericArgument {
    use proc_macro2::{TokenStream, TokenTree};
    let TokenTree::Literal(raw) = token else { return NumericArgument::Invalid };
    let literal = match syn::parse2::<Lit>(std::iter::once(token.clone()).collect::<TokenStream>()) {
        Ok(literal) => literal,
        Err(_) => return NumericArgument::Invalid,
    };
    if message {
        return match literal {
            Lit::Str(s) => NumericArgument::Message(s.value()),
            _ => NumericArgument::Invalid,
        };
    }
    let lexeme = match literal {
        Lit::Int(_) => {
            let spelling = raw.to_string();
            if spelling.is_empty() || !spelling.bytes().all(|b| b.is_ascii_digit()) {
                return NumericArgument::Invalid;
            }
            spelling
        }
        Lit::Str(s) => {
            let decoded = s.value();
            let digits = decoded.strip_prefix('-').unwrap_or(&decoded);
            let canonical = decoded == "0" || (!digits.is_empty()
                && digits.as_bytes()[0] != b'0' && digits.bytes().all(|b| b.is_ascii_digit()));
            if !canonical { return NumericArgument::Invalid; }
            decoded
        }
        _ => return NumericArgument::Invalid,
    };
    NumericArgument::Bound(lexeme.parse::<i128>().ok())
}

fn numeric_item(tokens: &[proc_macro2::TokenTree], order: usize) -> Option<NumericItem> {
    use proc_macro2::{Spacing, TokenTree};
    let Some(TokenTree::Ident(ident)) = tokens.first() else { return None };
    let (index, message) = numeric_name(&ident.to_string())?;
    if matches!(tokens.get(1), Some(TokenTree::Punct(p)) if p.as_char() == ':' && p.spacing() == Spacing::Joint)
        && matches!(tokens.get(2), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        return None;
    }
    let argument = match tokens {
        [_, TokenTree::Punct(eq), rhs] if eq.as_char() == '=' => numeric_literal(rhs, message),
        _ => NumericArgument::Invalid,
    };
    Some(NumericItem { index, message, span: ident.span(), order, argument })
}

fn numeric_rules(
    attrs: &[syn::Attribute],
    ty: &syn::Type,
    is_relation: bool,
) -> syn::Result<Vec<(usize, i128, Option<String>)>> {
    use proc_macro2::{Delimiter, Spacing, TokenTree};
    let mut items = Vec::new();
    // Preserve original literal spelling. Only ungrouped, definitely delimited
    // column items are examined. Stop at ambiguous angle/closure punctuation.
    for attr in attrs.iter().filter(|a| a.path.is_ident("column")) {
        let mut outer = attr.tokens.clone().into_iter();
        let group = match (outer.next(), outer.next()) {
            (Some(TokenTree::Group(g)), None) if g.delimiter() == Delimiter::Parenthesis => g,
            _ => continue,
        };
        let mut item = Vec::new();
        let mut ambiguous = false;
        for token in group.stream() {
            if matches!(&token, TokenTree::Punct(p) if matches!(p.as_char(), '<' | '>' | '|')) {
                // At a proven exact assignment with an already invalid first
                // RHS token, its diagnostic is attributable despite ambiguity.
                if let [TokenTree::Ident(name), TokenTree::Punct(eq), rhs, ..] = item.as_slice() {
                    if let Some((_, message)) = numeric_name(&name.to_string()) {
                        let assignment = eq.as_char() == '=' &&
                            !(eq.spacing() == Spacing::Joint &&
                              matches!(rhs, TokenTree::Punct(p) if matches!(p.as_char(), '=' | '>')));
                        if assignment && matches!(numeric_literal(rhs, message), NumericArgument::Invalid) {
                            if let Some(mut entry) = numeric_item(&item, items.len()) {
                                entry.argument = NumericArgument::Invalid;
                                items.push(entry);
                            }
                        }
                    }
                }
                ambiguous = true;
                break;
            }
            if matches!(&token, TokenTree::Punct(p) if p.as_char() == ',') {
                if let Some(entry) = numeric_item(&item, items.len()) { items.push(entry); }
                item.clear();
            } else {
                item.push(token);
            }
        }
        if !ambiguous {
            if let Some(entry) = numeric_item(&item, items.len()) { items.push(entry); }
        }
    }
    if items.is_empty() { return Ok(Vec::new()); }

    let item_name = |entry: &NumericItem| {
        if entry.message { format!("error_{}", BOUND_NAMES[entry.index]) }
        else { BOUND_NAMES[entry.index].to_owned() }
    };
    // Q1/Q2 malformed exact names; source-order within category.
    for message in [false, true] {
        if let Some(entry) = items.iter().find(|e| e.message == message &&
            matches!(&e.argument, NumericArgument::Invalid)) {
            let text = if message { format!("{} requires a string literal", item_name(entry)) }
            else { format!("{} requires an unsigned decimal integer literal or canonical signed decimal string", item_name(entry)) };
            return Err(syn::Error::new(entry.span, text));
        }
    }
    // Q3 duplicates, regardless of whether the values are identical.
    let mut seen = [false; 8];
    for entry in &items {
        let key = entry.index + if entry.message { 4 } else { 0 };
        if seen[key] { return Err(syn::Error::new(entry.span, format!("duplicate {}", item_name(entry)))); }
        seen[key] = true;
    }
    // Q4/Q5 fields.
    let first = &items[0];
    if is_relation {
        return Err(syn::Error::new(first.span, "numeric bounds are not supported on relation fields"));
    }
    let (min, max) = numeric_domain(ty).ok_or_else(|| syn::Error::new(first.span,
        "numeric bounds require i32, i64, Option<i32> or Option<i64>"))?;
    // Q6 orphan messages.
    for entry in items.iter().filter(|e| e.message) {
        if !seen[entry.index] {
            return Err(syn::Error::new(entry.span, format!("{} requires {}", item_name(entry), BOUND_NAMES[entry.index])));
        }
    }
    // Q7 representability; parse overflow is a range error, not lexical.
    let mut values = [None; 4];
    for entry in items.iter().filter(|e| !e.message) {
        let value = match &entry.argument {
            NumericArgument::Bound(Some(value)) if *value >= min && *value <= max => *value,
            _ => return Err(syn::Error::new(entry.span, format!("{} bound is outside the field type range", item_name(entry)))),
        };
        values[entry.index] = Some(value);
    }
    // Q8 conflict at the second bound on the same side, source order.
    let mut sides = [false; 2];
    for entry in items.iter().filter(|e| !e.message) {
        let side = entry.index / 2;
        if sides[side] {
            return Err(syn::Error::new(entry.span, if side == 0 {
                "numeric lower bounds are mutually exclusive"
            } else { "numeric upper bounds are mutually exclusive" }));
        }
        sides[side] = true;
    }
    // Q9 integer intersection including the field domain. Widened arithmetic
    // avoids overflow at original-width limits.
    let mut lo = min;
    let mut hi = max;
    for (index, value) in values.iter().enumerate() {
        if let Some(value) = value {
            match index {
                0 => lo = lo.max(*value + 1),
                1 => lo = lo.max(*value),
                2 => hi = hi.min(*value - 1),
                _ => hi = hi.min(*value),
            }
        }
    }
    if lo > hi {
        let last = items.iter().filter(|e| !e.message).max_by_key(|e| e.order).unwrap();
        return Err(syn::Error::new(last.span, "numeric bounds admit no representable integer"));
    }
    Ok(values.iter().enumerate().filter_map(|(index, value)| {
        let value = (*value)?;
        let message = items.iter().find(|e| e.index == index && e.message).and_then(|e|
            match &e.argument { NumericArgument::Message(message) => Some(message.clone()), _ => None });
        Some((index, value, message))
    }).collect())
}

#[proc_macro_derive(Entity, attributes(table, column, key, relation))]
pub fn entity(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_vis = input.vis.clone();
    let struct_name = input.ident;
    let order_helper = quote::format_ident!("__RqueryOrderColumnsFor{}", struct_name);

    // table attributes
    let mut table_name = struct_name.to_string();
    let mut table_schema: Option<String> = None;
    let mut sqlite_enabled = false;
    for attr in &input.attrs {
        if attr.path.is_ident("table") {
            if let Ok(Meta::List(list)) = attr.parse_meta() {
                for nested in list.nested.iter() {
                    match nested {
                        NestedMeta::Meta(Meta::NameValue(nv)) if nv.path.is_ident("name") => {
                            if let Lit::Str(s) = &nv.lit {
                                table_name = s.value();
                            }
                        }
                        NestedMeta::Meta(Meta::Path(p)) if p.is_ident("sqlite") => {
                            sqlite_enabled = true;
                        }
                        NestedMeta::Meta(Meta::NameValue(nv)) if nv.path.is_ident("schema") => {
                            if let Lit::Str(s) = &nv.lit {
                                table_schema = Some(s.value());
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let mut columns = Vec::new();
    let mut keys = Vec::new();
    let mut relations = Vec::new();
    let mut from_ms_fields = Vec::new();
    let mut from_pg_fields = Vec::new();
    let mut from_ms_fields_with_prefix = Vec::new();
    let mut from_pg_fields_with_prefix = Vec::new();
    let mut from_sqlite_fields = Vec::new();
    let mut from_sqlite_fields_with_prefix = Vec::new();
    let mut assoc_consts = Vec::new();
    let mut order_fields = Vec::new();
    let mut order_values = Vec::new();
    let mut insert_stmts = Vec::new();
    let mut sqlite_insert_stmts = Vec::new();
    let mut sqlite_update_stmts = Vec::new();
    let mut update_set_stmts = Vec::new();
    let mut update_where_stmts = Vec::new();
    let mut delete_where_stmts = Vec::new();
    let mut validate_stmts = Vec::new();
    let mut custom_bindings = Vec::new();
    let mut blank_errors: Option<syn::Error> = None;
    let mut first_key_col = String::new();
    let mut has_identity = false;
    let mut key_trait_impls = Vec::new();
    let mut dictionary_key_methods = quote! {};

    if let Data::Struct(ds) = input.data {
        if let Fields::Named(fields_named) = ds.fields {
            let conditional_fields: Vec<_> = fields_named.named.iter()
                .filter_map(|field| field.ident.clone().map(|ident| ConditionalField {
                    ident,
                    is_relation: field.attrs.iter().any(|attr| attr.path.is_ident("relation")),
                    is_bool: matches!(&field.ty, syn::Type::Path(p)
                        if p.qself.is_none() && p.path.is_ident("bool")),
                    comparison_type: validation_type(&field.ty),
                })).collect();
            for field in fields_named.named {
                let field_vis = field.vis.clone();
                let ident = field.ident.unwrap();
                let ty = field.ty.clone();

                let mut is_option = false;
                let mut is_string = false;
                let mut inner_ty = ty.clone();
                if let syn::Type::Path(tp) = &ty {
                    if tp.path.segments.len() == 1 && tp.path.segments[0].ident == "Option" {
                        is_option = true;
                        if let syn::PathArguments::AngleBracketed(args) = &tp.path.segments[0].arguments {
                            if let Some(syn::GenericArgument::Type(t)) = args.args.first() {
                                inner_ty = t.clone();
                                if let syn::Type::Path(itp) = t {
                                    if itp.path.is_ident("String") {
                                        is_string = true;
                                    }
                                }
                            }
                        }
                    } else if tp.path.is_ident("String")
                        || (sqlite_enabled && {
                            let names: Vec<_> = tp.path.segments.iter()
                                .map(|segment| segment.ident.to_string()).collect();
                            names == ["std", "string", "String"] || names == ["alloc", "string", "String"]
                        }) {
                        is_string = true;
                    }
                }

                // relation handling
                let mut is_relation = false;
                let mut rel_foreign_key = String::new();
                let mut rel_table = String::new();
                let mut rel_table_number: Option<u32> = None;
                let mut rel_ignore_in_update = false;
                let mut rel_ignore_in_insert = false;

                for attr in field.attrs.iter() {
                    if attr.path.is_ident("relation") {
                        is_relation = true;
                        if let Ok(Meta::List(list)) = attr.parse_meta() {
                            for nested in list.nested.iter() {
                                match nested {
                                    NestedMeta::Meta(Meta::NameValue(nv)) if nv.path.is_ident("foreign_key") => {
                                        if let Lit::Str(s) = &nv.lit {
                                            rel_foreign_key = s.value();
                                        }
                                    }
                                    NestedMeta::Meta(Meta::NameValue(nv)) if nv.path.is_ident("table") => {
                                        if let Lit::Str(s) = &nv.lit {
                                            rel_table = s.value();
                                        }
                                    }
                                    NestedMeta::Meta(Meta::NameValue(nv)) if nv.path.is_ident("table_number") => {
                                        if let Lit::Int(i) = &nv.lit {
                                            rel_table_number = i.base10_parse().ok();
                                        }
                                    }
                                    NestedMeta::Meta(Meta::Path(p)) if p.is_ident("ignore_in_update") => {
                                        rel_ignore_in_update = true;
                                    }
                                    NestedMeta::Meta(Meta::Path(p)) if p.is_ident("ignore_in_insert") => {
                                        rel_ignore_in_insert = true;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                let (not_blank, err_not_blank) = match blank_rule(&field.attrs, is_string, is_relation) {
                    Ok(rule) => rule,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors {
                            errors.combine(error);
                        } else {
                            blank_errors = Some(error);
                        }
                        continue;
                    }
                };
                let numeric = match numeric_rules(&field.attrs, &ty, is_relation) {
                    Ok(rules) => rules,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                let membership = match one_of_rule(&field.attrs, &ty, is_relation) {
                    Ok(rule) => rule,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                let strings = match string_rules(&field.attrs, &ty, is_relation) {
                    Ok(rules) => rules,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                let conditional = match conditional_rule(&field.attrs, &ty, is_relation, &ident, &conditional_fields) {
                    Ok(rule) => rule,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                let custom = match custom_rule(&field.attrs, &ty, is_relation) {
                    Ok(rule) => rule,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                let comparisons = match comparison_rules(&field.attrs, &ty, is_relation, &ident, &conditional_fields) {
                    Ok(rules) => rules,
                    Err(error) => {
                        if let Some(errors) = &mut blank_errors { errors.combine(error); }
                        else { blank_errors = Some(error); }
                        continue;
                    }
                };
                if is_relation {
                    let table_num_tokens = match rel_table_number {
                        Some(v) => quote! { Some(#v) },
                        None => quote! { None },
                    };
                    relations.push(quote! {
                        ::rquery_orm::mapping::RelationMeta {
                            name: stringify!(#ident),
                            foreign_key: #rel_foreign_key,
                            table: #rel_table,
                            table_number: #table_num_tokens,
                            ignore_in_update: #rel_ignore_in_update,
                            ignore_in_insert: #rel_ignore_in_insert,
                        }
                    });
                    // Relations are metadata only; loading related entities is explicit.
                    let default = quote! { #ident: ::std::default::Default::default() };
                    from_ms_fields.push(default.clone());
                    from_pg_fields.push(default.clone());
                    from_ms_fields_with_prefix.push(default.clone());
                    from_pg_fields_with_prefix.push(default.clone());
                    from_sqlite_fields.push(default.clone());
                    from_sqlite_fields_with_prefix.push(default);
                    continue;
                }

                // column and key attributes
                let mut col_name = ident.to_string();
                let mut col_name_lit: Option<syn::LitStr> = None;
                let mut is_key = false;
                let mut is_identity = false;
                let mut required = false;
                let mut allow_null = false;
                let mut max_length: Option<usize> = None;
                let mut min_length: Option<usize> = None;
                let mut allow_empty = true;
                let mut regex: Option<String> = None;
                let mut err_max_length: Option<String> = None;
                let mut err_min_length: Option<String> = None;
                let mut err_required: Option<String> = None;
                let mut err_allow_null: Option<String> = None;
                let mut err_allow_empty: Option<String> = None;
                let mut err_regex: Option<String> = None;
                let mut ignore = false;
                let mut ignore_in_update = false;
                let mut ignore_in_insert = false;
                let mut ignore_in_delete = false;
                let mut key_ignore_in_update = false;
                let mut key_ignore_in_insert = false;

                for attr in field.attrs.iter() {
                    if attr.path.is_ident("column") {
                        if let Ok(Meta::List(list)) = attr.parse_meta() {
                            for nested in list.nested.iter() {
                                match nested {
                                    NestedMeta::Meta(Meta::NameValue(nv)) => {
                                        if nv.path.is_ident("name") {
                                            if let Lit::Str(s) = &nv.lit { col_name = s.value(); }
                                        } else if nv.path.is_ident("max_length") {
                                            if let Lit::Int(i) = &nv.lit { max_length = i.base10_parse().ok(); }
                                        } else if nv.path.is_ident("min_length") {
                                            if let Lit::Int(i) = &nv.lit { min_length = i.base10_parse().ok(); }
                                        } else if nv.path.is_ident("regex") {
                                            if let Lit::Str(s) = &nv.lit { regex = Some(s.value()); }
                                        } else if nv.path.is_ident("error_max_length") {
                                            if let Lit::Str(s) = &nv.lit { err_max_length = Some(s.value()); }
                                        } else if nv.path.is_ident("error_min_length") {
                                            if let Lit::Str(s) = &nv.lit { err_min_length = Some(s.value()); }
                                        } else if nv.path.is_ident("error_required") {
                                            if let Lit::Str(s) = &nv.lit { err_required = Some(s.value()); }
                                        } else if nv.path.is_ident("error_allow_null") {
                                            if let Lit::Str(s) = &nv.lit { err_allow_null = Some(s.value()); }
                                        } else if nv.path.is_ident("error_allow_empty") {
                                            if let Lit::Str(s) = &nv.lit { err_allow_empty = Some(s.value()); }
                                        } else if nv.path.is_ident("error_regex") {
                                            if let Lit::Str(s) = &nv.lit { err_regex = Some(s.value()); }
                                        } else if nv.path.is_ident("allow_empty") {
                                            if let Lit::Bool(b) = &nv.lit { allow_empty = b.value; }
                                        } else if nv.path.is_ident("required") {
                                            if let Lit::Bool(b) = &nv.lit { required = b.value; }
                                        } else if nv.path.is_ident("allow_null") {
                                            if let Lit::Bool(b) = &nv.lit { allow_null = b.value; }
                                        } else if nv.path.is_ident("ignore_in_update") {
                                            if let Lit::Bool(b) = &nv.lit { ignore_in_update = b.value; }
                                        } else if nv.path.is_ident("ignore_in_insert") {
                                            if let Lit::Bool(b) = &nv.lit { ignore_in_insert = b.value; }
                                        } else if nv.path.is_ident("ignore_in_delete") {
                                            if let Lit::Bool(b) = &nv.lit { ignore_in_delete = b.value; }
                                        } else if nv.path.is_ident("ignore") {
                                            if let Lit::Bool(b) = &nv.lit { ignore = b.value; }
                                        }
                                    }
                                    NestedMeta::Meta(Meta::Path(p)) => {
                                        if p.is_ident("required") { required = true; }
                                        else if p.is_ident("allow_null") { allow_null = true; }
                                        else if p.is_ident("allow_empty") { allow_empty = true; }
                                        else if p.is_ident("ignore") { ignore = true; }
                                        else if p.is_ident("ignore_in_update") { ignore_in_update = true; }
                                        else if p.is_ident("ignore_in_insert") { ignore_in_insert = true; }
                                        else if p.is_ident("ignore_in_delete") { ignore_in_delete = true; }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    } else if attr.path.is_ident("key") {
                        is_key = true;
                        if let Ok(Meta::List(list)) = attr.parse_meta() {
                            for nested in list.nested.iter() {
                                match nested {
                                    NestedMeta::Meta(Meta::NameValue(nv)) => {
                                        if nv.path.is_ident("is_identity") {
                                            if let Lit::Bool(b) = &nv.lit { is_identity = b.value; }
                                        } else if nv.path.is_ident("name") {
                                            if let Lit::Str(s) = &nv.lit { col_name = s.value(); }
                                        } else if nv.path.is_ident("ignore_in_update") {
                                            if let Lit::Bool(b) = &nv.lit { key_ignore_in_update = b.value; }
                                        } else if nv.path.is_ident("ignore_in_insert") {
                                            if let Lit::Bool(b) = &nv.lit { key_ignore_in_insert = b.value; }
                                        }
                                    }
                                    NestedMeta::Meta(Meta::Path(p)) => {
                                        if p.is_ident("ignore_in_update") { key_ignore_in_update = true; }
                                        else if p.is_ident("ignore_in_insert") { key_ignore_in_insert = true; }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                // literal for column name token
                let col_name_lit_inner = syn::LitStr::new(&col_name, proc_macro2::Span::call_site());

                let max_length_token = match max_length { Some(v) => quote! { Some(#v) }, None => quote! { None } };
                let min_length_token = match min_length { Some(v) => quote! { Some(#v) }, None => quote! { None } };
                let regex_token = match regex.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_max_length_token = match err_max_length.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_min_length_token = match err_min_length.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_required_token = match err_required.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_allow_null_token = match err_allow_null.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_allow_empty_token = match err_allow_empty.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };
                let err_regex_token = match err_regex.as_ref() { Some(s) => quote! { Some(#s) }, None => quote! { None } };

                columns.push(quote! {
                    ::rquery_orm::mapping::ColumnMeta {
                        name: #col_name_lit_inner,
                        required: #required,
                        allow_null: #allow_null,
                        max_length: #max_length_token,
                        min_length: #min_length_token,
                        allow_empty: #allow_empty,
                        regex: #regex_token,
                        error_max_length: #err_max_length_token,
                        error_min_length: #err_min_length_token,
                        error_required: #err_required_token,
                        error_allow_null: #err_allow_null_token,
                        error_allow_empty: #err_allow_empty_token,
                        error_regex: #err_regex_token,
                        ignore: #ignore,
                        ignore_in_update: #ignore_in_update,
                        ignore_in_insert: #ignore_in_insert,
                        ignore_in_delete: #ignore_in_delete,
                    }
                });

                if is_key {
                    keys.push(quote! {
                        ::rquery_orm::mapping::KeyMeta {
                            column: #col_name,
                            is_identity: #is_identity,
                            ignore_in_update: #key_ignore_in_update,
                            ignore_in_insert: #key_ignore_in_insert,
                        }
                    });
                    if first_key_col.is_empty() {
                        first_key_col = col_name.clone();
                        dictionary_key_methods = quote! {
                            fn sqlite_dictionary_key_kind() -> Option<::rquery_orm::DictionaryKeyKind> {
                                ::rquery_orm::DictionaryKey::kind_of::<#ty>()
                            }
                            fn sqlite_dictionary_key(&self) -> Option<::rquery_orm::DictionaryKey> {
                                ::rquery_orm::DictionaryKey::from_key(&self.#ident)
                            }
                        };
                        if let syn::Type::Path(tp) = &ty {
                            if tp.qself.is_none() {
                                if tp.path.is_ident("i32") {
                                                                        key_trait_impls.push(quote! { impl ::rquery_orm::mapping::KeyAsInt for #struct_name { fn key(&self) -> i32 { self.#ident } } });
                                } else if tp.path.is_ident("String") {
                                                                        key_trait_impls.push(quote! { impl ::rquery_orm::mapping::KeyAsString for #struct_name { fn key(&self) -> String { self.#ident.clone() } } });
                                } else {
                                    let last = tp.path.segments.last().unwrap().ident.to_string();
                                    if last == "Uuid" {
                                                                                key_trait_impls.push(quote! { impl ::rquery_orm::mapping::KeyAsGuid for #struct_name { fn key(&self) -> uuid::Uuid { self.#ident } } });
                                    }
                                }
                            }
                        }
                    }
                    if is_identity { has_identity = true; }
                }

                // push associated const for this column
                assoc_consts.push(quote! { pub const #ident: &'static str = #col_name_lit_inner; });
                order_fields.push(quote! { #field_vis #ident: ::rquery_orm::query::OrderColumn<#struct_name> });
                order_values.push(quote! { #ident: ::rquery_orm::query::OrderColumn::__from_mapped_name(#col_name_lit_inner) });

                if ignore && !is_key {
                    from_sqlite_fields.push(quote! { #ident: ::std::default::Default::default() });
                    from_sqlite_fields_with_prefix.push(quote! { #ident: ::std::default::Default::default() });
                } else {
                    from_sqlite_fields.push(quote! { #ident: row.get::<#ty>(#col_name_lit_inner)? });
                    from_sqlite_fields_with_prefix.push(quote! {
                        #ident: row.get_prefixed::<#ty>(&column_prefix, #col_name_lit_inner)?
                    });
                }

                if is_option {
                    if is_string {
                        from_ms_fields.push(quote! { #ident: row.try_get::<&str, _>(#col_name_lit_inner)?.map(|v| v.to_string()) });
                        from_ms_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get::<&str, _>(k.as_str())?.map(|v| v.to_string()) } });
                    } else {
                        from_ms_fields.push(quote! { #ident: row.try_get::<#inner_ty, _>(#col_name_lit_inner)? });
                        from_ms_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get::<#inner_ty, _>(k.as_str())? } });
                    }
                    from_pg_fields.push(quote! { #ident: row.try_get(#col_name_lit_inner)? });
                    from_pg_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get(k.as_str())? } });
                } else {
                    if is_string {
                        from_ms_fields.push(quote! { #ident: row.try_get::<&str, _>(#col_name_lit_inner)?.unwrap().to_string() });
                        from_ms_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get::<&str, _>(k.as_str())?.unwrap().to_string() } });
                    } else {
                        from_ms_fields.push(quote! { #ident: row.try_get::<#inner_ty, _>(#col_name_lit_inner)?.unwrap() });
                        from_ms_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get::<#inner_ty, _>(k.as_str())?.unwrap() } });
                    }
                    from_pg_fields.push(quote! { #ident: row.try_get(#col_name_lit_inner)? });
                    from_pg_fields_with_prefix.push(quote! { #ident: { let k = format!("{}_{}", prefix, #col_name_lit_inner); row.try_get(k.as_str())? } });
                }

                if !is_identity && !ignore && !ignore_in_insert && !key_ignore_in_insert {
                    sqlite_insert_stmts.push(quote! {
                        values.push((#col_name, self.#ident.clone().to_param()));
                    });
                    insert_stmts.push(quote! {
                        cols.push(#col_name);
                        vals.push(match style {
                            ::rquery_orm::query::PlaceholderStyle::AtP => format!("@P{}", idx),
                            ::rquery_orm::query::PlaceholderStyle::Dollar => format!("${}", idx),
                        });
                        params.push(self.#ident.clone().to_param());
                        idx += 1;
                    });
                }

                if !is_key {
                    if !ignore && !ignore_in_update {
                        sqlite_update_stmts.push(quote! {
                            values.push((#col_name, self.#ident.clone().to_param()));
                        });
                        update_set_stmts.push(quote! {
                            sets.push(format!("{} = {}", #col_name, match style {
                                ::rquery_orm::query::PlaceholderStyle::AtP => format!("@P{}", idx),
                                ::rquery_orm::query::PlaceholderStyle::Dollar => format!("${}", idx),
                            }));
                            params.push(self.#ident.clone().to_param());
                            idx += 1;
                        });
                    }
                } else if !key_ignore_in_update {
                    if !ignore && !ignore_in_update && !is_identity {
                        sqlite_update_stmts.push(quote! {
                            values.push((#col_name, self.#ident.clone().to_param()));
                        });
                    }
                    update_where_stmts.push(quote! {
                        wheres.push(format!("{} = {}", #col_name, match style {
                            ::rquery_orm::query::PlaceholderStyle::AtP => format!("@P{}", idx),
                            ::rquery_orm::query::PlaceholderStyle::Dollar => format!("${}", idx),
                        }));
                        params.push(self.#ident.clone().to_param());
                        idx += 1;
                    });
                    delete_where_stmts.push(quote! {
                        wheres.push(format!("{} = {}", #col_name, match style {
                            ::rquery_orm::query::PlaceholderStyle::AtP => format!("@P{}", idx),
                            ::rquery_orm::query::PlaceholderStyle::Dollar => format!("${}", idx),
                        }));
                        params.push(self.#ident.clone().to_param());
                        idx += 1;
                    });
                }

                // validation generation
                let field_literal = col_name.clone();
                let required_push = if let Some(msg) = err_required.clone() {
                    quote! { errors.push(#msg.to_string()); }
                } else {
                    let n = field_literal.clone();
                    quote! { errors.push(format!("{} is required", #n)); }
                };
                // Only insert a branch for an opted-in field; legacy generated tokens stay unchanged.
                let conditional_presence = if let Some((trigger, custom)) = conditional {
                    let message = custom.unwrap_or_else(|| format!("{} is required", field_literal));
                    quote! { else if self.#trigger { errors.push(#message.to_string()); } }
                } else {
                    quote! {}
                };
                let allow_null_push = if let Some(msg) = err_allow_null.clone() {
                    quote! { errors.push(#msg.to_string()); }
                } else {
                    let n = field_literal.clone();
                    quote! { errors.push(format!("{} cannot be null", #n)); }
                };
                let allow_empty_push = if let Some(msg) = err_allow_empty.clone() {
                    quote! { errors.push(#msg.to_string()); }
                } else {
                    let n = field_literal.clone();
                    quote! { errors.push(format!("{} cannot be empty", #n)); }
                };
                let max_check = if let Some(max) = max_length {
                    let err_push = if let Some(msg) = err_max_length.clone() {
                        quote! { errors.push(#msg.to_string()); }
                    } else {
                        let n = field_literal.clone();
                        quote! { errors.push(format!("{} exceeds max length {}", #n, #max)); }
                    };
                    quote! { if value.len() > #max { #err_push } }
                } else { quote! {} };
                let min_check = if let Some(min) = min_length {
                    let err_push = if let Some(msg) = err_min_length.clone() {
                        quote! { errors.push(#msg.to_string()); }
                    } else {
                        let n = field_literal.clone();
                        quote! { errors.push(format!("{} below min length {}", #n, #min)); }
                    };
                    quote! { if value.len() < #min { #err_push } }
                } else { quote! {} };
                let regex_check = if let Some(re) = regex.clone() {
                    let err_push = if let Some(msg) = err_regex.clone() {
                        quote! { errors.push(#msg.to_string()); }
                    } else {
                        let n = field_literal.clone();
                        quote! { errors.push(format!("{} has invalid format", #n)); }
                    };
                    quote! {{
                        static RE: ::std::sync::OnceLock<::regex::Regex> = ::std::sync::OnceLock::new();
                        let re = RE.get_or_init(|| ::regex::Regex::new(#re).unwrap());
                        if !re.is_match(value) { #err_push }
                    }}
                } else { quote! {} };
                let blank_check = if not_blank {
                    let message = err_not_blank.unwrap_or_else(|| format!("{} cannot be blank", field_literal));
                    quote! { if value.trim().is_empty() { errors.push(#message.to_string()); } }
                } else { quote! {} };
                let one_of_check = if let Some((values, custom)) = membership {
                    let message = custom.unwrap_or_else(|| format!("{} is not an allowed value", field_literal));
                    quote! {
                        if ![#(#values),*].contains(&value.as_str()) {
                            errors.push(#message.to_string());
                        }
                    }
                } else { quote! {} };
                let string_checks: Vec<_> = strings.iter().enumerate().filter_map(|(index, rule)| {
                    let (needle, custom) = rule.as_ref()?;
                    let (predicate, suffix) = match index {
                        0 => (quote! { value.as_str().starts_with(#needle) }, "has invalid prefix"),
                        1 => (quote! { value.as_str().ends_with(#needle) }, "has invalid suffix"),
                        _ => (quote! { value.as_str().contains(#needle) }, "is missing required substring"),
                    };
                    let message = custom.clone().unwrap_or_else(|| format!("{} {}", field_literal, suffix));
                    Some(quote! { if !(#predicate) { errors.push(#message.to_string()); } })
                }).collect();
                let custom_check = if let Some((path, message)) = custom {
                    let message = message.unwrap_or_else(|| format!("{} fails custom validation", field_literal));
                    let (arg_type, arg) = if is_string {
                        (quote! { &str }, quote! { value.as_str() })
                    } else {
                        (quote! { &#inner_ty }, quote! { value })
                    };
                    // Resolve named callbacks before generated value/errors locals
                    // can shadow an ordinary unqualified function path.
                    let binding = syn::Ident::new(
                        &format!("__rquery_custom_validator_{}", custom_bindings.len()),
                        proc_macro2::Span::mixed_site(),
                    );
                    custom_bindings.push(quote! { let #binding: fn(#arg_type) -> bool = #path; });
                    quote! {{
                        if !#binding(#arg) { errors.push(#message.to_string()); }
                    }}
                } else { quote! {} };
                let numeric_checks: Vec<_> = numeric.iter().map(|(index, bound, custom)| {
                    // All bounds already fit the exact field type; compare in that
                    // type, not via a possibly lossy conversion of entity data.
                    let bound = *bound;
                    let threshold = quote! { (#bound as #inner_ty) };
                    let (predicate, phrase) = match index {
                        0 => (quote! { *value > #threshold }, "greater than"),
                        1 => (quote! { *value >= #threshold }, "greater than or equal to"),
                        2 => (quote! { *value < #threshold }, "less than"),
                        _ => (quote! { *value <= #threshold }, "less than or equal to"),
                    };
                    let message = custom.clone().unwrap_or_else(||
                        format!("{} must be {} {}", field_literal, phrase, bound));
                    quote! { if !(#predicate) { errors.push(#message.to_string()); } }
                }).collect();
                let comparison_checks: Vec<_> = comparisons.iter()
                    .map(|rule| comparison_check(rule, &field_literal)).collect();
                if is_option {
                    let some_branch = if is_string {
                        quote! {
                            if value.is_empty() {
                                if #required {
                                    #required_push
                                } #conditional_presence else if !#allow_empty {
                                    #allow_empty_push
                                }
                            }
                            #max_check
                            #min_check
                            #regex_check
                            #blank_check
                            #one_of_check
                            #(#string_checks)*
                            #(#comparison_checks)*
                            #custom_check
                        }
                    } else {
                        quote! { #(#numeric_checks)* #(#comparison_checks)* #custom_check }
                    };
                    validate_stmts.push(quote! {
                        match &self.#ident {
                            None => {
                                if #required {
                                    #required_push
                                } #conditional_presence else if !#allow_null {
                                    #allow_null_push
                                }
                            }
                            Some(value) => { #some_branch }
                        }
                    });
                } else if is_string {
                    validate_stmts.push(quote! {
                        let value = &self.#ident;
                        if value.is_empty() {
                            if #required {
                                #required_push
                            } #conditional_presence else if !#allow_empty {
                                #allow_empty_push
                            }
                        }
                        #max_check
                        #min_check
                        #regex_check
                        #blank_check
                        #one_of_check
                        #(#string_checks)*
                        #(#comparison_checks)*
                        #custom_check
                    });
                } else if !numeric_checks.is_empty() || !comparison_checks.is_empty() || !custom_check.is_empty() {
                    validate_stmts.push(quote! {
                        let value = &self.#ident;
                        #(#numeric_checks)*
                        #(#comparison_checks)*
                        #custom_check
                    });
                }
            }
        }
    }

    if let Some(errors) = blank_errors {
        return errors.to_compile_error().into();
    }

    let table_name_lit = syn::LitStr::new(&table_name, proc_macro2::Span::call_site());
    let schema_tokens = match table_schema {
        Some(s) => {
            let s_lit = syn::LitStr::new(&s, proc_macro2::Span::call_site());
            quote! { Some(#s_lit) }
        }
        None => quote! { None },
    };
    let first_key_col_literal = first_key_col.clone();

    let sqlite_impl = if sqlite_enabled {
        quote! {
        impl ::rquery_orm::FromSqliteRow for #struct_name {
            fn from_sqlite_row(row: &::rquery_orm::SqliteRow<'_, '_>) -> ::std::result::Result<Self, ::rquery_orm::SqliteMappingError> {
                Ok(Self { #(#from_sqlite_fields),* })
            }

            fn from_sqlite_row_with_prefix(row: &::rquery_orm::SqliteRow<'_, '_>, prefix: &str) -> ::std::result::Result<Self, ::rquery_orm::SqliteMappingError> {
                let column_prefix = format!("{}_", prefix);
                Ok(Self { #(#from_sqlite_fields_with_prefix),* })
            }
        }

        }
    } else {
        quote! {}
    };

    let sqlite_named_methods = if sqlite_enabled {
        quote! {
            fn from_row_sqlite(row: &::rquery_orm::SqliteRow<'_, '_>) -> anyhow::Result<Self> {
                Ok(<Self as ::rquery_orm::FromSqliteRow>::from_sqlite_row(row)?)
            }

            fn supports_sqlite() -> bool {
                true
            }

            #dictionary_key_methods
        }
    } else {
        quote! {}
    };

    let sqlite_prefixed_methods = if sqlite_enabled {
        quote! {
            fn from_row_sqlite_with(row: &::rquery_orm::SqliteRow<'_, '_>, prefix: &str) -> anyhow::Result<Self> {
                Ok(<Self as ::rquery_orm::FromSqliteRow>::from_sqlite_row_with_prefix(row, prefix)?)
            }

            fn supports_sqlite_prefix() -> bool {
                true
            }
        }
    } else {
        quote! {}
    };

    let sqlite_insert_method = if sqlite_enabled {
        quote! {
            fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, ::rquery_orm::SqlParam)>> {
                use ::rquery_orm::query::ToParam;
                let mut values = Vec::new();
                #(#sqlite_insert_stmts)*
                Some(values)
            }
            fn sqlite_update_values(&self) -> Option<Vec<(&'static str, ::rquery_orm::SqlParam)>> {
                use ::rquery_orm::query::ToParam;
                let mut values = Vec::new();
                #(#sqlite_update_stmts)*
                Some(values)
            }
        }
    } else {
        quote! {}
    };

    let expanded = quote! {
        impl ::rquery_orm::mapping::Entity for #struct_name {
            fn table() -> &'static ::rquery_orm::mapping::TableMeta {
                static TABLE_META: ::rquery_orm::mapping::TableMeta = ::rquery_orm::mapping::TableMeta {
                    name: #table_name_lit,
                    schema: #schema_tokens,
                    columns: &[#(#columns),*],
                    keys: &[#(#keys),*],
                    relations: &[#(#relations),*],
                };
                &TABLE_META
            }
        }

        #sqlite_impl

        impl ::rquery_orm::mapping::FromRowNamed for #struct_name {
            fn from_row_ms(row: &tiberius::Row) -> anyhow::Result<Self> {
                Ok(Self { #(#from_ms_fields),* })
            }
            fn from_row_pg(row: &tokio_postgres::Row) -> anyhow::Result<Self> {
                Ok(Self { #(#from_pg_fields),* })
            }
            #sqlite_named_methods
        }

        impl ::rquery_orm::mapping::FromRowWithPrefix for #struct_name {
            fn from_row_ms_with(row: &tiberius::Row, prefix: &str) -> anyhow::Result<Self> {
                Ok(Self { #(#from_ms_fields_with_prefix),* })
            }
            fn from_row_pg_with(row: &tokio_postgres::Row, prefix: &str) -> anyhow::Result<Self> {
                Ok(Self { #(#from_pg_fields_with_prefix),* })
            }
            #sqlite_prefixed_methods
        }

        impl ::rquery_orm::mapping::Validatable for #struct_name {
            fn validate(&self) -> Result<(), Vec<String>> {
                #(#custom_bindings)*
                let mut errors = Vec::new();
                #(#validate_stmts)*
                if errors.is_empty() { Ok(()) } else { Err(errors) }
            }
        }

        impl ::rquery_orm::mapping::Persistable for #struct_name {
            #sqlite_insert_method
            fn build_insert(&self, style: ::rquery_orm::query::PlaceholderStyle) -> (String, Vec<::rquery_orm::query::SqlParam>, bool) {
                use ::rquery_orm::query::ToParam;
                let mut cols: Vec<&str> = Vec::new();
                let mut vals: Vec<String> = Vec::new();
                let mut params = Vec::new();
                let mut idx = 1;
                #(#insert_stmts)*
                let sql = format!("INSERT INTO {} ({}) VALUES ({})", #table_name, cols.join(", "), vals.join(", "));
                (sql, params, #has_identity)
            }

            fn build_update(&self, style: ::rquery_orm::query::PlaceholderStyle) -> (String, Vec<::rquery_orm::query::SqlParam>) {
                use ::rquery_orm::query::ToParam;
                let mut sets: Vec<String> = Vec::new();
                let mut wheres: Vec<String> = Vec::new();
                let mut params = Vec::new();
                let mut idx = 1;
                #(#update_set_stmts)*
                #(#update_where_stmts)*
                let sql = format!("UPDATE {} SET {} WHERE {}", #table_name, sets.join(", "), wheres.join(" AND "));
                (sql, params)
            }

            fn build_delete(&self, style: ::rquery_orm::query::PlaceholderStyle) -> (String, Vec<::rquery_orm::query::SqlParam>) {
                use ::rquery_orm::query::ToParam;
                let mut wheres: Vec<String> = Vec::new();
                let mut params = Vec::new();
                let mut idx = 1;
                #(#delete_where_stmts)*
                let sql = format!("DELETE FROM {} WHERE {}", #table_name, wheres.join(" AND "));
                (sql, params)
            }

            fn build_delete_by_key(key: ::rquery_orm::query::SqlParam, style: ::rquery_orm::query::PlaceholderStyle) -> (String, Vec<::rquery_orm::query::SqlParam>) {
                let placeholder = match style {
                    ::rquery_orm::query::PlaceholderStyle::AtP => "@P1".to_string(),
                    ::rquery_orm::query::PlaceholderStyle::Dollar => "$1".to_string(),
                };
                let sql = format!("DELETE FROM {} WHERE {} = {}", #table_name, #first_key_col_literal, placeholder);
                (sql, vec![key])
            }
        }

        impl #struct_name {
            pub const TABLE: &'static str = #table_name_lit;
            #(#assoc_consts)*
        }

        #(#key_trait_impls)*

        const _: () = {
            // The associated type is lexically scoped to this derive; only
            // the original entity/field visibility is exposed.
            #struct_vis struct #order_helper {
                #(#order_fields),*
            }
            impl ::rquery_orm::query::OrderColumns for #struct_name {
                type Columns = #order_helper;
                fn columns() -> Self::Columns {
                    #order_helper { #(#order_values),* }
                }
            }
        };
    };

    TokenStream::from(expanded)
}

struct ProjectionEntityArg(syn::Path);
impl syn::parse::Parse for ProjectionEntityArg {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let key: syn::Ident = input.parse()?;
        if key != "entity" { return Err(syn::Error::new(key.span(),"expected projection(entity = EntityPath)")); }
        input.parse::<syn::Token![=]>()?;
        let path: syn::Path = input.parse()?;
        if !input.is_empty() || path.segments.iter().any(|s| !matches!(&s.arguments,syn::PathArguments::None)) {
            return Err(syn::Error::new_spanned(path,"expected plain entity type path"));
        }
        Ok(Self(path))
    }
}
struct ProjectionSourceArg(syn::Ident);
impl syn::parse::Parse for ProjectionSourceArg {
    fn parse(input:syn::parse::ParseStream<'_>)->syn::Result<Self> {
        let key:syn::Ident=input.parse()?;
        if key!="source" { return Err(syn::Error::new(key.span(),"expected projection(source = field)")); }
        input.parse::<syn::Token![=]>()?;
        let source:syn::Ident=input.parse()?;
        if !input.is_empty() { return Err(syn::Error::new(source.span(),"expected direct source field")); }
        Ok(Self(source))
    }
}
#[proc_macro_derive(Projection, attributes(projection))]
pub fn projection_derive(input:TokenStream)->TokenStream {
    let input=parse_macro_input!(input as DeriveInput);
    expand_projection(input).unwrap_or_else(syn::Error::into_compile_error).into()
}
fn expand_projection(input:DeriveInput)->syn::Result<proc_macro2::TokenStream> {
    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&input.generics,"projection does not support generic DTOs"));
    }
    let name=&input.ident;
    let attrs:Vec<_>=input.attrs.iter().filter(|a|a.path.is_ident("projection")).collect();
    if attrs.len()!=1 { return Err(syn::Error::new_spanned(name,"projection requires exactly one entity attribute")); }
    let entity=attrs[0].parse_args::<ProjectionEntityArg>()?.0;
    let fields=match &input.data {
        Data::Struct(data)=>match &data.fields {
            Fields::Named(f) if !f.named.is_empty()=>&f.named,
            _=>return Err(syn::Error::new_spanned(name,"projection requires a nonempty named struct")),
        },
        _=>return Err(syn::Error::new_spanned(name,"projection requires a nonempty named struct")),
    };
    let mut seen=std::collections::HashSet::new();
    let mut descriptors=Vec::new();
    let mut values=Vec::new();
    for (index,field) in fields.iter().enumerate() {
        let ident=field.ident.as_ref().ok_or_else(||syn::Error::new_spanned(field,"named DTO field required"))?;
        let attrs:Vec<_>=field.attrs.iter().filter(|a|a.path.is_ident("projection")).collect();
        if attrs.len()>1 { return Err(syn::Error::new_spanned(ident,"duplicate projection source attribute")); }
        let source=if let Some(attr)=attrs.first() { attr.parse_args::<ProjectionSourceArg>()?.0 } else { ident.clone() };
        if !seen.insert(source.to_string()) { return Err(syn::Error::new_spanned(source,"duplicate projection source field")); }
        let ty=&field.ty;
        let alias=syn::LitStr::new(&format!("rq_proj_{index}"),ident.span());
        descriptors.push(quote! {{
            let _:fn(&#entity)->*const #ty=|entity|::core::ptr::addr_of!(entity.#source);
            columns.#source
        }});
        values.push(quote! { #ident: <#ty as ::rquery_orm::query::ProjectionScalar>::__decode(row,#alias)? });
    }
    Ok(quote! {
        impl ::rquery_orm::Projection for #name {
            type Entity=#entity;
            fn __columns()->::std::vec::Vec<::rquery_orm::query::OrderColumn<Self::Entity>> {
                let columns=<#entity as ::rquery_orm::query::OrderColumns>::columns();
                ::std::vec![#(#descriptors),*]
            }
            fn __decode(row:&::rquery_orm::query::ProjectionRow<'_>)->::std::result::Result<Self,::rquery_orm::query::ProjectionError> {
                Ok(Self{#(#values),*})
            }
        }
    })
}
