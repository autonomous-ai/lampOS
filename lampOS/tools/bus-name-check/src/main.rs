//! Check source names with the bus's own validator, without opening a socket.
use quote::ToTokens;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
use syn::{
    Expr, Item, Lit, Pat,
    spanned::Spanned,
    visit::{self, Visit},
};

// Compile the actual product rules; a grammar change cannot leave a copy stale.
#[allow(dead_code)]
#[path = "../../../crates/bus/src/name.rs"]
mod bus_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Topic,
    Subscriber,
    Source,
}
impl Role {
    fn check(self, text: &str) -> Result<(), std::io::Error> {
        match self {
            Self::Topic => bus_name::topic(text),
            Self::Subscriber => bus_name::subscriber(text),
            Self::Source => bus_name::source(text),
        }
    }
}
fn arguments(method: &str) -> &'static [(usize, Role)] {
    match method {
        "subscribe" | "subscribe_typed" => &[(0, Role::Topic), (1, Role::Subscriber)],
        "publisher"
        | "publisher_declared"
        | "publisher_with_cadence_clock"
        | "publisher_declared_with_cadence_clock" => &[(0, Role::Topic), (2, Role::Source)],
        "latest" | "declaration" | "publishers" | "drops" | "subscribers" => &[(0, Role::Topic)],
        "Logger::start" => &[(1, Role::Source)],
        "Logger::spawn" => &[(0, Role::Source)],
        "NameIn::on_topic" => &[(1, Role::Topic)],
        "NameIn::on_topic_as" => &[(1, Role::Topic), (2, Role::Subscriber)],
        "NameIn::from_environment_as" => &[(0, Role::Topic), (1, Role::Subscriber)],
        "LeaseReader::open" | "LeaseReader::with_clock" | "LeaseWatch::open" | "BusEars::named" => {
            &[(1, Role::Subscriber)]
        }
        _ => &[],
    }
}
#[derive(Clone, Default)]
struct Values {
    strings: BTreeSet<String>,
    unknown: bool,
}
impl Values {
    fn one(s: String) -> Self {
        Self {
            strings: BTreeSet::from([s]),
            unknown: false,
        }
    }
    fn unknown() -> Self {
        Self {
            unknown: true,
            ..Self::default()
        }
    }
    fn merge(&mut self, other: Self) {
        self.strings.extend(other.strings);
        self.unknown |= other.unknown;
    }
}
fn freeze(v: Values, span: proc_macro2::Span) -> Expr {
    let strings = v.strings.iter().map(|s| syn::LitStr::new(s, span));
    let unknown = v.unknown;
    // A set of possible scalar values has no array order or shape. Keep it
    // distinct from a real array so indexing can never select its sorted set.
    Expr::Verbatim(quote::quote!(__bus_name_values(#unknown, #(#strings),*)))
}
type Bindings = BTreeMap<String, Expr>;
#[derive(Default)]
struct Constants {
    values: BTreeMap<String, Vec<Expr>>,
    owner: Vec<String>,
    module: String,
}
impl Constants {
    fn add(&mut self, name: &str, expr: &Expr) {
        // Keep only exact namespace paths. A globally unique bare name or
        // short Type::CONST spelling does not establish a lexical binding.
        let owner = self
            .owner
            .last()
            .map(|owner| format!("{owner}::"))
            .unwrap_or_default();
        self.values
            .entry(format!("{}::{owner}{name}", self.module))
            .or_default()
            .push(expr.clone());
    }
}
impl<'a> Visit<'a> for Constants {
    // Function-local items are resolved by Scan's lexical bindings, never
    // recorded as if they were addressable module or associated constants.
    fn visit_item_fn(&mut self, _node: &'a syn::ItemFn) {}
    fn visit_impl_item_fn(&mut self, _node: &'a syn::ImplItemFn) {}
    fn visit_item_const(&mut self, node: &'a syn::ItemConst) {
        self.add(&node.ident.to_string(), &node.expr);
    }
    fn visit_item_static(&mut self, node: &'a syn::ItemStatic) {
        self.add(&node.ident.to_string(), &node.expr);
    }
    fn visit_item_impl(&mut self, node: &'a syn::ItemImpl) {
        let owner = node.self_ty.to_token_stream().to_string().replace(' ', "");
        self.owner.push(owner);
        visit::visit_item_impl(self, node);
        self.owner.pop();
    }
    fn visit_impl_item_const(&mut self, node: &'a syn::ImplItemConst) {
        self.add(&node.ident.to_string(), &node.expr);
    }
    fn visit_item_mod(&mut self, node: &'a syn::ItemMod) {
        let saved = self.module.clone();
        self.module.push_str(&format!("::{}", node.ident));
        visit::visit_item_mod(self, node);
        self.module = saved;
    }
}
fn expr_key(expr: &Expr) -> String {
    expr.to_token_stream().to_string().replace(' ', "")
}
fn effect_free(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(_) | Expr::Path(_) | Expr::Verbatim(_) => true,
        Expr::Reference(e) => e.mutability.is_none() && effect_free(&e.expr),
        Expr::Paren(e) => effect_free(&e.expr),
        Expr::Group(e) => effect_free(&e.expr),
        Expr::Index(e) => effect_free(&e.expr) && effect_free(&e.index),
        Expr::Field(e) => effect_free(&e.base),
        Expr::Array(e) => e.elems.iter().all(effect_free),
        Expr::Tuple(e) => e.elems.iter().all(effect_free),
        Expr::Block(e) => e.block.stmts.iter().all(|stmt| match stmt {
            syn::Stmt::Local(local) => local
                .init
                .as_ref()
                .is_some_and(|init| init.diverge.is_none() && effect_free(&init.expr)),
            syn::Stmt::Expr(expr, _) => effect_free(expr),
            _ => false,
        }),
        Expr::If(e) => {
            effect_free(&e.cond)
                && effect_free(&Expr::Block(syn::ExprBlock {
                    attrs: Vec::new(),
                    label: None,
                    block: e.then_branch.clone(),
                }))
                && e.else_branch
                    .as_ref()
                    .is_none_or(|(_, expr)| effect_free(expr))
        }
        Expr::Match(e) => {
            effect_free(&e.expr)
                && e.arms.iter().all(|arm| {
                    arm.guard
                        .as_ref()
                        .is_none_or(|(_, guard)| effect_free(guard))
                        && effect_free(&arm.body)
                })
        }
        Expr::MethodCall(e) => {
            [
                "as_str",
                "to_string",
                "to_owned",
                "clone",
                "into",
                "iter",
                "repeat",
            ]
            .contains(&e.method.to_string().as_str())
                && effect_free(&e.receiver)
                && e.args.iter().all(effect_free)
        }
        // Arbitrary calls, macros, assignments and control flow can change
        // another binding. The value resolver does not interpret their effects.
        _ => false,
    }
}
fn values(expr: &Expr, local: &Bindings, constants: &Constants, depth: usize) -> Values {
    if depth > 20 {
        return Values::unknown();
    }
    let recurse = |expr| values(expr, local, constants, depth + 1);
    match expr {
        Expr::Verbatim(tokens) => {
            let Ok(call) = syn::parse2::<syn::ExprCall>(tokens.clone()) else {
                return Values::unknown();
            };
            if expr_key(&call.func) != "__bus_name_values" {
                return Values::unknown();
            }
            let Some(Expr::Lit(syn::ExprLit {
                lit: Lit::Bool(unknown),
                ..
            })) = call.args.first()
            else {
                return Values::unknown();
            };
            let mut out = Values {
                unknown: unknown.value,
                ..Values::default()
            };
            for argument in call.args.iter().skip(1) {
                out.merge(recurse(argument));
            }
            out
        }
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(s) => Values::one(s.value()),
            Lit::Int(s) => Values::one(s.base10_digits().to_owned()),
            _ => Values::unknown(),
        },
        Expr::Reference(e) => recurse(&e.expr),
        Expr::Paren(e) => recurse(&e.expr),
        Expr::Group(e) => recurse(&e.expr),
        Expr::Path(p) => {
            let key = expr_key(expr);
            if let Some(expr) = local.get(&key) {
                return recurse(expr);
            }
            if p.path.segments.len() == 1 || imported_path(p, local) {
                return Values::unknown();
            }
            let candidates = constants.values.get(&key);
            // Conflicting definitions behind cfgs are not one known value.
            if let Some(candidates) = candidates
                && candidates
                    .iter()
                    .map(expr_key)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 1
            {
                return values(&candidates[0], &Bindings::new(), constants, depth + 1);
            }
            Values::unknown()
        }
        Expr::Array(a) => {
            if !a.elems.iter().all(effect_free) {
                return Values::unknown();
            }
            let mut out = Values::default();
            for e in &a.elems {
                out.merge(recurse(e));
            }
            out
        }
        Expr::Index(e) => {
            let Expr::Array(array) = structure(&e.expr, local, constants, depth + 1) else {
                return Values::unknown();
            };
            let Some(index) = known_index(&e.index, local, constants, depth + 1) else {
                return Values::unknown();
            };
            array
                .elems
                .iter()
                .nth(index)
                .map(recurse)
                .unwrap_or_else(Values::unknown)
        }
        Expr::Field(e) => {
            let (Expr::Tuple(tuple), syn::Member::Unnamed(index)) =
                (structure(&e.base, local, constants, depth + 1), &e.member)
            else {
                return Values::unknown();
            };
            tuple
                .elems
                .iter()
                .nth(index.index as usize)
                .map(recurse)
                .unwrap_or_else(Values::unknown)
        }
        Expr::Tuple(a) => {
            if !a.elems.iter().all(effect_free) {
                return Values::unknown();
            }
            let mut out = Values::default();
            for e in &a.elems {
                out.merge(recurse(e));
            }
            out
        }
        Expr::If(e) => {
            if !effect_free(&e.cond) {
                return Values::unknown();
            }
            let mut branch = local.clone();
            bind_condition(&e.cond, &mut branch, constants);
            let mut out = values(
                &Expr::Block(syn::ExprBlock {
                    attrs: Vec::new(),
                    label: None,
                    block: e.then_branch.clone(),
                }),
                &branch,
                constants,
                depth + 1,
            );
            out.merge(
                e.else_branch
                    .as_ref()
                    .map(|(_, e)| recurse(e))
                    .unwrap_or_else(Values::unknown),
            );
            out
        }
        Expr::Match(e) => {
            if !effect_free(&e.expr)
                || e.arms.iter().any(|arm| {
                    arm.guard
                        .as_ref()
                        .is_some_and(|(_, guard)| !effect_free(guard))
                })
            {
                return Values::unknown();
            }
            let mut out = Values::default();
            for arm in &e.arms {
                let mut branch = local.clone();
                mask_pattern(&arm.pat, &mut branch);
                out.merge(values(&arm.body, &branch, constants, depth + 1));
            }
            out
        }
        Expr::Block(e) => {
            let mut inner = local.clone();
            for stmt in &e.block.stmts {
                match stmt {
                    syn::Stmt::Local(l) => {
                        if let Some(init) = &l.init {
                            if init.diverge.is_some() || !effect_free(&init.expr) {
                                return Values::unknown();
                            }
                            bind_pattern(&l.pat, &init.expr, &mut inner, constants);
                        } else {
                            mask_pattern(&l.pat, &mut inner);
                        }
                    }
                    syn::Stmt::Expr(Expr::Assign(a), _) => {
                        if !effect_free(&a.left) || !effect_free(&a.right) {
                            return Values::unknown();
                        }
                        assign_value(&a.left, &a.right, &mut inner, constants);
                    }
                    syn::Stmt::Expr(tail, None)
                        if std::ptr::eq(stmt, e.block.stmts.last().unwrap()) =>
                    {
                        return values(tail, &inner, constants, depth + 1);
                    }
                    // Do not use stale outer bindings across unmodelled work.
                    _ => return Values::unknown(),
                }
            }
            Values::unknown()
        }
        Expr::MethodCall(e)
            if ["as_str", "to_string", "to_owned", "clone", "into", "iter"]
                .contains(&e.method.to_string().as_str())
                && e.args.is_empty() =>
        {
            recurse(&e.receiver)
        }
        Expr::MethodCall(e) if e.method == "repeat" && e.args.len() == 1 => {
            let base = recurse(&e.receiver);
            let count = recurse(&e.args[0]);
            if !base.unknown
                && !count.unknown
                && count.strings.len() == 1
                && let Ok(n) = count.strings.first().unwrap().parse::<usize>()
                && n <= 4096
            {
                return Values {
                    strings: base.strings.into_iter().map(|s| s.repeat(n)).collect(),
                    unknown: false,
                };
            }
            Values::unknown()
        }
        Expr::MethodCall(e) if e.method == "fetch_add" || e.method == "load" => {
            let key = expr_key(&e.receiver);
            // Only a static declaration in this lexical scope supplies a
            // bound. A same-named static in another module proves nothing.
            let Some(Expr::Verbatim(marker)) = local.get(&key) else {
                return Values::unknown();
            };
            let max = match marker.to_string().as_str() {
                "__bus_atomic_u64" => u64::MAX.to_string(),
                "__bus_atomic_u32" => u32::MAX.to_string(),
                "__bus_atomic_u16" => u16::MAX.to_string(),
                "__bus_atomic_u8" => u8::MAX.to_string(),
                _ => return Values::unknown(),
            };
            Values {
                strings: BTreeSet::from(["0".to_owned(), max]),
                unknown: false,
            }
        }
        Expr::Macro(e) if e.mac.path.is_ident("format") => {
            let Ok(parts) = e.mac.parse_body_with(
                syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated,
            ) else {
                return Values::unknown();
            };
            let Some(Expr::Lit(first)) = parts.first() else {
                return Values::unknown();
            };
            let Lit::Str(template) = &first.lit else {
                return Values::unknown();
            };
            let template = template.value();
            // The audited generated names use one plain numeric capture. Do
            // not pretend arbitrary Rust formatting is statically resolved.
            let Some((prefix, rest)) = template.split_once('{') else {
                return Values::one(template);
            };
            let Some((capture, suffix)) = rest.split_once('}') else {
                return Values::unknown();
            };
            if prefix.contains('}') || suffix.contains(['{', '}']) || capture.contains([':', '!']) {
                return Values::unknown();
            }
            let positional = parts
                .iter()
                .skip(1)
                .filter(|p| !matches!(p, Expr::Assign(_)));
            let argument = if capture.is_empty() {
                positional.into_iter().next().cloned()
            } else if let Ok(index) = capture.parse::<usize>() {
                positional.into_iter().nth(index).cloned()
            } else if let Ok(ident) = syn::parse_str::<syn::Ident>(capture) {
                parts
                    .iter()
                    .skip(1)
                    .find_map(|part| match part {
                        Expr::Assign(a) if expr_key(&a.left) == capture => Some((*a.right).clone()),
                        _ => None,
                    })
                    .or_else(|| Some(syn::parse_quote!(#ident)))
            } else {
                None
            };
            let Some(argument) = argument else {
                return Values::unknown();
            };
            let inner = values(&argument, local, constants, depth + 1);
            Values {
                strings: inner
                    .strings
                    .into_iter()
                    .map(|s| format!("{prefix}{s}{suffix}"))
                    .collect(),
                unknown: inner.unknown,
            }
        }
        Expr::Macro(e) if e.mac.path.is_ident("concat") => {
            let Ok(parts) = e.mac.parse_body_with(
                syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated,
            ) else {
                return Values::unknown();
            };
            let mut text = String::new();
            for part in &parts {
                let v = values(part, local, constants, depth + 1);
                if v.unknown || v.strings.len() != 1 {
                    return Values::unknown();
                }
                text.push_str(v.strings.first().unwrap());
            }
            Values::one(text)
        }
        _ => Values::unknown(),
    }
}
fn pattern_names(pat: &Pat) -> Vec<String> {
    #[derive(Default)]
    struct Names(Vec<String>);
    impl<'a> Visit<'a> for Names {
        fn visit_pat_ident(&mut self, pat: &'a syn::PatIdent) {
            self.0.push(pat.ident.to_string());
            visit::visit_pat_ident(self, pat);
        }
    }
    let mut names = Names::default();
    names.visit_pat(pat);
    names.0
}
fn mask_pattern(pat: &Pat, local: &mut Bindings) {
    for name in pattern_names(pat) {
        local.insert(name, Expr::Verbatim(Default::default()));
    }
}
const GLOB_IMPORT: &str = "__bus_name_glob_import";
fn import_names(tree: &syn::UseTree, prefix: Option<&syn::Ident>) -> Vec<String> {
    match tree {
        syn::UseTree::Path(path) => import_names(&path.tree, Some(&path.ident)),
        syn::UseTree::Name(name) if name.ident == "self" => {
            prefix.map(ToString::to_string).into_iter().collect()
        }
        syn::UseTree::Name(name) => vec![name.ident.to_string()],
        syn::UseTree::Rename(rename) => vec![rename.rename.to_string()],
        syn::UseTree::Group(group) => group
            .items
            .iter()
            .flat_map(|tree| import_names(tree, prefix))
            .collect(),
        syn::UseTree::Glob(_) => vec![GLOB_IMPORT.to_owned()],
    }
}
fn imported_path(path: &syn::ExprPath, local: &Bindings) -> bool {
    local.contains_key(GLOB_IMPORT)
        || path.path.segments.iter().any(|segment| {
            local.get(&segment.ident.to_string()).is_some_and(|value| {
            matches!(value, Expr::Verbatim(marker) if marker.to_string() == "__bus_name_import")
        })
        })
}
fn known_index(
    expr: &Expr,
    local: &Bindings,
    constants: &Constants,
    depth: usize,
) -> Option<usize> {
    // Selection must not evaluate an index block/condition against the old
    // aggregate before that expression mutates it. The visitor applies those
    // effects for subsequent arguments; this unsupported selection is unknown.
    match expr {
        Expr::Lit(syn::ExprLit {
            lit: Lit::Int(_), ..
        })
        | Expr::Path(_) => {}
        Expr::Paren(e) => return known_index(&e.expr, local, constants, depth + 1),
        Expr::Group(e) => return known_index(&e.expr, local, constants, depth + 1),
        _ => return None,
    }
    let resolved = values(expr, local, constants, depth);
    if resolved.unknown || resolved.strings.len() != 1 {
        return None;
    }
    resolved.strings.first()?.parse().ok()
}
fn structure(expr: &Expr, local: &Bindings, constants: &Constants, depth: usize) -> Expr {
    if depth > 20 {
        return Expr::Verbatim(Default::default());
    }
    match expr {
        Expr::Array(array) if !array.elems.iter().all(effect_free) => {
            Expr::Verbatim(Default::default())
        }
        Expr::Tuple(tuple) if !tuple.elems.iter().all(effect_free) => {
            Expr::Verbatim(Default::default())
        }
        Expr::Reference(e) => structure(&e.expr, local, constants, depth + 1),
        Expr::Paren(e) => structure(&e.expr, local, constants, depth + 1),
        Expr::Group(e) => structure(&e.expr, local, constants, depth + 1),
        Expr::Path(path) => {
            let key = expr_key(expr);
            if let Some(bound) = local.get(&key) {
                return structure(bound, local, constants, depth + 1);
            }
            if path.path.segments.len() == 1 || imported_path(path, local) {
                return Expr::Verbatim(Default::default());
            }
            if let Some(candidates) = constants.values.get(&key)
                && candidates
                    .iter()
                    .map(expr_key)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 1
            {
                return structure(&candidates[0], &Bindings::new(), constants, depth + 1);
            }
            expr.clone()
        }
        Expr::Index(e) => {
            let Expr::Array(array) = structure(&e.expr, local, constants, depth + 1) else {
                return Expr::Verbatim(Default::default());
            };
            known_index(&e.index, local, constants, depth + 1)
                .and_then(|index| array.elems.iter().nth(index))
                .map(|element| structure(element, local, constants, depth + 1))
                .unwrap_or_else(|| Expr::Verbatim(Default::default()))
        }
        Expr::Field(e) => {
            let (Expr::Tuple(tuple), syn::Member::Unnamed(index)) =
                (structure(&e.base, local, constants, depth + 1), &e.member)
            else {
                return Expr::Verbatim(Default::default());
            };
            tuple
                .elems
                .iter()
                .nth(index.index as usize)
                .map(|element| structure(element, local, constants, depth + 1))
                .unwrap_or_else(|| Expr::Verbatim(Default::default()))
        }
        _ => expr.clone(),
    }
}
fn frozen_binding(expr: &Expr, local: &Bindings, constants: &Constants) -> Expr {
    match structure(expr, local, constants, 0) {
        Expr::Array(mut array) => {
            array.elems = array
                .elems
                .iter()
                .map(|e| frozen_binding(e, local, constants))
                .collect();
            Expr::Array(array)
        }
        Expr::Tuple(mut tuple) => {
            tuple.elems = tuple
                .elems
                .iter()
                .map(|e| frozen_binding(e, local, constants))
                .collect();
            Expr::Tuple(tuple)
        }
        _ => freeze(values(expr, local, constants, 0), expr.span()),
    }
}
fn bind_pattern(pat: &Pat, expr: &Expr, local: &mut Bindings, constants: &Constants) {
    let resolved = structure(expr, local, constants, 0);
    match (pat, &resolved) {
        (Pat::Ident(p), _) => {
            let binding = frozen_binding(expr, local, constants);
            local.insert(p.ident.to_string(), binding);
            if let Some((_, subpat)) = &p.subpat {
                mask_pattern(subpat, local);
            }
        }
        (Pat::Tuple(p), Expr::Tuple(e)) if p.elems.len() == e.elems.len() => {
            for (p, e) in p.elems.iter().zip(&e.elems) {
                bind_pattern(p, e, local, constants);
            }
        }
        (Pat::Tuple(p), Expr::Array(e)) => {
            for (index, pat) in p.elems.iter().enumerate() {
                let elems = e
                    .elems
                    .iter()
                    .map(|expr| match expr {
                        Expr::Tuple(tuple) => tuple
                            .elems
                            .iter()
                            .nth(index)
                            .cloned()
                            .unwrap_or_else(|| Expr::Verbatim(Default::default())),
                        _ => Expr::Verbatim(Default::default()),
                    })
                    .collect();
                bind_pattern(
                    pat,
                    &Expr::Array(syn::ExprArray {
                        attrs: Vec::new(),
                        bracket_token: Default::default(),
                        elems,
                    }),
                    local,
                    constants,
                );
            }
        }
        (Pat::Type(p), _) => bind_pattern(&p.pat, expr, local, constants),
        (Pat::Reference(p), _) => bind_pattern(&p.pat, expr, local, constants),
        _ => mask_pattern(pat, local),
    }
}
fn root_binding(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Path(p) => p.path.get_ident().map(ToString::to_string),
        Expr::Index(e) => root_binding(&e.expr),
        Expr::Field(e) => root_binding(&e.base),
        Expr::Reference(e) => root_binding(&e.expr),
        Expr::Paren(e) => root_binding(&e.expr),
        _ => None,
    }
}
fn possibly_mutated(block: &syn::Block) -> BTreeSet<String> {
    #[derive(Default)]
    struct Writes(BTreeSet<String>);
    impl<'a> Visit<'a> for Writes {
        fn visit_expr(&mut self, expr: &'a Expr) {
            let target = match expr {
                Expr::Assign(e) => Some(e.left.as_ref()),
                Expr::Reference(e) if e.mutability.is_some() => Some(e.expr.as_ref()),
                // Treat a method as potentially mutating here. This helper
                // only handles the ambiguous write-plus-shadow case.
                Expr::MethodCall(e) => Some(e.receiver.as_ref()),
                Expr::Binary(e)
                    if matches!(
                        e.op,
                        syn::BinOp::AddAssign(_)
                            | syn::BinOp::SubAssign(_)
                            | syn::BinOp::MulAssign(_)
                            | syn::BinOp::DivAssign(_)
                            | syn::BinOp::RemAssign(_)
                            | syn::BinOp::BitXorAssign(_)
                            | syn::BinOp::BitAndAssign(_)
                            | syn::BinOp::BitOrAssign(_)
                            | syn::BinOp::ShlAssign(_)
                            | syn::BinOp::ShrAssign(_)
                    ) =>
                {
                    Some(e.left.as_ref())
                }
                _ => None,
            };
            if let Some(name) = target.and_then(root_binding) {
                self.0.insert(name);
            }
            visit::visit_expr(self, expr);
        }
    }
    let mut writes = Writes::default();
    writes.visit_block(block);
    writes.0
}
fn assign_value(left: &Expr, right: &Expr, local: &mut Bindings, constants: &Constants) {
    let Some(name) = root_binding(left) else {
        return;
    };
    if matches!(left, Expr::Path(_)) {
        let binding = frozen_binding(right, local, constants);
        local.insert(name, binding);
    } else {
        let mut aggregate = local.get(&name).cloned();
        let slot = match (left, &mut aggregate) {
            (Expr::Index(index), Some(Expr::Array(array)))
                if matches!(index.expr.as_ref(), Expr::Path(_)) =>
            {
                known_index(&index.index, local, constants, 0)
                    .and_then(|n| array.elems.iter_mut().nth(n))
            }
            (Expr::Field(field), Some(Expr::Tuple(tuple)))
                if matches!(field.base.as_ref(), Expr::Path(_)) =>
            {
                if let syn::Member::Unnamed(index) = &field.member {
                    tuple.elems.iter_mut().nth(index.index as usize)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(slot) = slot {
            *slot = frozen_binding(right, local, constants);
            local.insert(name, aggregate.unwrap());
        } else {
            // Uncertain mutation destroys shape as well as the old values.
            local.insert(name, Expr::Verbatim(Default::default()));
        }
    }
}
fn bind_condition(expr: &Expr, local: &mut Bindings, constants: &Constants) {
    match expr {
        Expr::Let(e) => bind_pattern(&e.pat, &e.expr, local, constants),
        Expr::Binary(e) if matches!(e.op, syn::BinOp::And(_)) => {
            bind_condition(&e.left, local, constants);
            bind_condition(&e.right, local, constants);
        }
        Expr::Paren(e) => bind_condition(&e.expr, local, constants),
        _ => {}
    }
}
#[derive(Debug)]
struct Finding {
    path: String,
    line: usize,
    function: String,
    method: String,
    role: Role,
    value: Option<String>,
    error: Option<String>,
    expression: String,
}
fn expected_refusal(f: &Finding) -> bool {
    let Some(value) = f.value.as_deref() else {
        return false;
    };
    match (f.path.as_str(), f.function.as_str(), f.role) {
        (
            "crates/bus/tests/it/bus.rs",
            "invalid_topic_and_subscriber_names_are_refused_before_anything_is_created",
            Role::Topic,
        ) => {
            [
                "../x",
                "a//b",
                "A",
                "/x",
                "",
                "..",
                "a/../b",
                "a/",
                "servos/subs",
                "latest",
                "servos/pubs",
                "declaration",
                "room.state",
                "light.wanted",
                "lamp-body/pose",
                "2d/pose",
            ]
            .contains(&value)
                || value == "x".repeat(97)
        }
        (
            "crates/bus/tests/it/bus.rs",
            "invalid_topic_and_subscriber_names_are_refused_before_anything_is_created",
            Role::Subscriber | Role::Source,
        ) => {
            [
                "",
                "a.b",
                "a/b",
                "../x",
                "A",
                "a b",
                "lamp-body",
                "_a",
                "2a",
            ]
            .contains(&value)
                || value == "n".repeat(33)
        }
        (
            "crates/bus/tests/it/bus.rs",
            "a_publisher_is_listed_while_it_shows_itself_alive_and_not_after",
            Role::Topic,
        ) => f.method == "publishers" && value == "../x",
        (
            "crates/bus/src/publisher_clock_tests.rs",
            "undeclared_construction_and_invalid_names_or_declarations_do_not_read_the_clock",
            Role::Topic,
        ) => value == "bad.topic",
        (
            "crates/bus/src/publisher_clock_tests.rs",
            "undeclared_construction_and_invalid_names_or_declarations_do_not_read_the_clock",
            Role::Source,
        ) => value == "BadSource",
        (
            "crates/bus/src/logging/tests.rs",
            "startup_refuses_bad_root_names_and_conflicting_declarations",
            Role::Source,
        ) => f.method == "Logger::start" && value == "Bad Part",
        (
            "crates/setup/tests/it/bus_names.rs",
            "the_old_change_name_is_refused_by_the_bus",
            Role::Subscriber,
        ) => value == "setup-change",
        (
            "crates/world/tests/program.rs",
            "the_old_publisher_name_is_refused_by_the_bus",
            Role::Source,
        ) => value == "lamp-world",
        _ => false,
    }
}
struct Scan<'a> {
    constants: &'a Constants,
    local: Bindings,
    path: String,
    function: String,
    findings: Vec<Finding>,
    calls: usize,
}
impl Scan<'_> {
    fn items_in<'item>(&mut self, items: impl IntoIterator<Item = &'item Item>) {
        let items = items.into_iter().collect::<Vec<_>>();
        self.imports_in(items.iter().filter_map(|item| match item {
            Item::Use(item) => Some(item.clone()),
            _ => None,
        }));
        let mut counts = BTreeMap::<String, usize>::new();
        for item in &items {
            let name = match item {
                Item::Const(item) => Some(item.ident.to_string()),
                Item::Static(item) => Some(item.ident.to_string()),
                _ => None,
            };
            if let Some(name) = name {
                *counts.entry(name).or_default() += 1;
            }
        }
        // All items shadow outer bindings throughout this lexical scope.
        // Multiple cfg alternatives are not one known value or atomic type.
        // Mask before resolving aliases, not only when their calls are seen.
        for name in counts.keys() {
            self.local
                .insert(name.clone(), Expr::Verbatim(Default::default()));
        }
        self.constants_in(items.iter().filter_map(|item| match item {
            Item::Const(item) if counts[&item.ident.to_string()] == 1 => Some(item.clone()),
            _ => None,
        }));
        self.statics_in(items.iter().filter_map(|item| match item {
            Item::Static(item) if counts[&item.ident.to_string()] == 1 => Some(item.clone()),
            _ => None,
        }));
    }
    fn imports_in(&mut self, items: impl IntoIterator<Item = syn::ItemUse>) {
        for item in items {
            for name in import_names(&item.tree, None) {
                if name == GLOB_IMPORT {
                    // A glob may shadow an outer binding too. Its exports
                    // are unresolved; explicit declarations loaded after
                    // imports can still establish their own local values.
                    for value in self.local.values_mut() {
                        *value = Expr::Verbatim(quote::quote!(__bus_name_import));
                    }
                }
                self.local
                    .insert(name, Expr::Verbatim(quote::quote!(__bus_name_import)));
            }
        }
    }
    fn statics_in(&mut self, items: impl IntoIterator<Item = syn::ItemStatic>) {
        for item in items {
            let kind = match item.ty.as_ref() {
                syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                _ => None,
            };
            let marker = match kind.as_deref() {
                Some("AtomicU64") => Some(quote::quote!(__bus_atomic_u64)),
                Some("AtomicU32") => Some(quote::quote!(__bus_atomic_u32)),
                Some("AtomicU16") => Some(quote::quote!(__bus_atomic_u16)),
                Some("AtomicU8") => Some(quote::quote!(__bus_atomic_u8)),
                _ => None,
            };
            let binding = marker
                .map(Expr::Verbatim)
                .unwrap_or_else(|| frozen_binding(&item.expr, &self.local, self.constants));
            self.local.insert(item.ident.to_string(), binding);
        }
    }
    fn constants_in(&mut self, items: impl IntoIterator<Item = syn::ItemConst>) {
        let mut scope = self.local.clone();
        let items = items.into_iter().collect::<Vec<_>>();
        for c in &items {
            scope.insert(c.ident.to_string(), (*c.expr).clone());
        }
        for c in items {
            let resolved = frozen_binding(&c.expr, &scope, self.constants);
            self.local.insert(c.ident.to_string(), resolved);
        }
    }

    fn check(&mut self, method: &str, args: &[&Expr], resolved_args: &[Values], shift: usize) {
        if arguments(method).is_empty() || args.len() <= shift {
            return;
        }
        self.calls += 1;
        for &(index, role) in arguments(method) {
            let Some(expr) = args.get(index + shift) else {
                continue;
            };
            let resolved = resolved_args[index + shift].clone();
            let line = expr.span().start().line;
            for text in resolved.strings {
                let error = role.check(&text).err().map(|e| e.to_string());
                self.findings.push(Finding {
                    path: self.path.clone(),
                    line,
                    function: self.function.clone(),
                    method: method.to_owned(),
                    role,
                    value: Some(text),
                    error,
                    expression: expr_key(expr),
                });
            }
            if resolved.unknown {
                self.findings.push(Finding {
                    path: self.path.clone(),
                    line,
                    function: self.function.clone(),
                    method: method.to_owned(),
                    role,
                    value: None,
                    error: None,
                    expression: expr_key(expr),
                });
            }
        }
    }
    fn evaluate_arguments(
        &mut self,
        args: &syn::punctuated::Punctuated<Expr, syn::Token![,]>,
        roles: &[(usize, Role)],
        shift: usize,
    ) -> Vec<Values> {
        if roles.is_empty() {
            for arg in args {
                self.visit_expr(arg);
            }
            return Vec::new();
        }
        args.iter()
            .enumerate()
            .map(|(index, arg)| {
                // Freeze this argument before evaluating the next one. A later
                // argument can mutate a local already passed by value here.
                let resolved = if roles
                    .iter()
                    .any(|(role_index, _)| role_index + shift == index)
                {
                    values(arg, &self.local, self.constants, 0)
                } else {
                    Values::unknown()
                };
                self.visit_expr(arg);
                resolved
            })
            .collect()
    }
    fn bind(&mut self, pat: &Pat, expr: &Expr) {
        bind_pattern(pat, expr, &mut self.local, self.constants);
    }
    fn merge_branches(&mut self, base: &Bindings, branches: &[Bindings]) {
        self.local = base.clone();
        for (name, original) in base {
            if branches
                .iter()
                .all(|branch| branch.get(name).map(expr_key) == Some(expr_key(original)))
            {
                continue;
            }
            let mut possibilities = values(original, base, self.constants, 0);
            for branch in branches {
                if let Some(value) = branch.get(name) {
                    possibilities.merge(values(value, branch, self.constants, 0));
                }
            }
            self.local
                .insert(name.clone(), freeze(possibilities, original.span()));
        }
    }
    fn invalidate(&mut self, expr: &Expr) {
        if let Some(name) = root_binding(expr) {
            self.local.insert(name, Expr::Verbatim(Default::default()));
        }
    }
}
impl<'a> Visit<'a> for Scan<'_> {
    fn visit_file(&mut self, node: &'a syn::File) {
        self.local.clear();
        self.items_in(&node.items);
        visit::visit_file(self, node);
    }
    fn visit_block(&mut self, node: &'a syn::Block) {
        let saved = self.local.clone();
        let declared = node
            .stmts
            .iter()
            .flat_map(|stmt| match stmt {
                syn::Stmt::Local(local) => pattern_names(&local.pat),
                syn::Stmt::Item(Item::Const(c)) => vec![c.ident.to_string()],
                syn::Stmt::Item(Item::Static(s)) => vec![s.ident.to_string()],
                syn::Stmt::Item(Item::Use(u)) => import_names(&u.tree, None),
                _ => Vec::new(),
            })
            .collect::<BTreeSet<_>>();
        // Rust item constants can be referenced before their declaration.
        self.items_in(node.stmts.iter().filter_map(|s| match s {
            syn::Stmt::Item(item) => Some(item),
            _ => None,
        }));
        visit::visit_block(self, node);
        let after = self.local.clone();
        self.local = saved;
        for (name, value) in after {
            if self.local.contains_key(&name) && !declared.contains(&name) {
                self.local.insert(name, value);
            }
        }
        // An assignment can precede a later shadowing declaration. Restoring
        // the pre-block binding would then invent an unchanged outer value.
        for name in declared.intersection(&possibly_mutated(node)) {
            if self.local.contains_key(name) {
                self.local
                    .insert(name.clone(), Expr::Verbatim(Default::default()));
            }
        }
    }
    fn visit_item_const(&mut self, node: &'a syn::ItemConst) {
        visit::visit_item_const(self, node);
    }
    fn visit_local(&mut self, node: &'a syn::Local) {
        let captured = node
            .init
            .as_ref()
            .map(|init| frozen_binding(&init.expr, &self.local, self.constants));
        visit::visit_local(self, node);
        if let Some(captured) = captured {
            self.bind(&node.pat, &captured);
        } else {
            mask_pattern(&node.pat, &mut self.local);
        }
    }
    fn visit_expr_for_loop(&mut self, node: &'a syn::ExprForLoop) {
        let saved = self.local.clone();
        self.bind(&node.pat, &node.expr);
        // A loop variable ranges over possible elements; the iterable's
        // shape is not the shape of one element. Keep only its value set.
        for name in pattern_names(&node.pat) {
            if let Some(bound) = self.local.get(&name) {
                let resolved = values(bound, &self.local, self.constants, 0);
                self.local.insert(name, freeze(resolved, bound.span()));
            }
        }
        visit::visit_expr_for_loop(self, node);
        let mut after = self.local.clone();
        for name in pattern_names(&node.pat) {
            if let Some(old) = saved.get(&name) {
                after.insert(name, old.clone());
            }
        }
        self.merge_branches(&saved, &[after]);
    }
    fn visit_expr_if(&mut self, node: &'a syn::ExprIf) {
        self.visit_expr(&node.cond);
        let saved = self.local.clone();
        bind_condition(&node.cond, &mut self.local, self.constants);
        let scoped = self.local.clone();
        self.visit_block(&node.then_branch);
        let mut yes = self.local.clone();
        // Condition-bound names are scoped to the then branch.
        for (name, value) in &scoped {
            if saved.get(name).map(expr_key) != Some(expr_key(value)) {
                if let Some(old) = saved.get(name) {
                    yes.insert(name.clone(), old.clone());
                } else {
                    yes.remove(name);
                }
            }
        }
        self.local = saved.clone();
        if let Some((_, no)) = &node.else_branch {
            self.visit_expr(no);
        }
        let no = self.local.clone();
        self.merge_branches(&saved, &[yes, no]);
    }
    fn visit_expr_match(&mut self, node: &'a syn::ExprMatch) {
        self.visit_expr(&node.expr);
        let saved = self.local.clone();
        let mut branches = Vec::new();
        for arm in &node.arms {
            self.local = saved.clone();
            mask_pattern(&arm.pat, &mut self.local);
            if let Some((_, guard)) = &arm.guard {
                self.visit_expr(guard);
            }
            self.visit_expr(&arm.body);
            let mut after = self.local.clone();
            for name in pattern_names(&arm.pat) {
                if let Some(old) = saved.get(&name) {
                    after.insert(name, old.clone());
                }
            }
            branches.push(after);
        }
        self.merge_branches(&saved, &branches);
    }
    fn visit_expr_closure(&mut self, node: &'a syn::ExprClosure) {
        let saved = self.local.clone();
        for pat in &node.inputs {
            mask_pattern(pat, &mut self.local);
        }
        self.visit_expr(&node.body);
        let after = self.local.clone();
        self.local = saved;
        let params = node
            .inputs
            .iter()
            .flat_map(pattern_names)
            .collect::<BTreeSet<_>>();
        for (name, original) in &mut self.local {
            if !params.contains(name) && after.get(name).map(expr_key) != Some(expr_key(original)) {
                // Whether/when the closure runs is outside the source guard.
                *original = Expr::Verbatim(Default::default());
            }
        }
    }
    fn visit_expr_while(&mut self, node: &'a syn::ExprWhile) {
        self.visit_expr(&node.cond);
        let saved = self.local.clone();
        bind_condition(&node.cond, &mut self.local, self.constants);
        let scoped = self.local.clone();
        self.visit_block(&node.body);
        let mut after = self.local.clone();
        for (name, value) in &scoped {
            if saved.get(name).map(expr_key) != Some(expr_key(value))
                && let Some(old) = saved.get(name)
            {
                after.insert(name.clone(), old.clone());
            }
        }
        self.merge_branches(&saved, &[after]);
    }
    fn visit_item_fn(&mut self, node: &'a syn::ItemFn) {
        let old = self.function.clone();
        let saved = self.local.clone();
        self.function = node.sig.ident.to_string();
        for arg in &node.sig.inputs {
            if let syn::FnArg::Typed(arg) = arg {
                mask_pattern(&arg.pat, &mut self.local);
            }
        }
        visit::visit_item_fn(self, node);
        self.function = old;
        self.local = saved;
    }
    fn visit_impl_item_fn(&mut self, node: &'a syn::ImplItemFn) {
        let old = self.function.clone();
        let saved = self.local.clone();
        self.function = node.sig.ident.to_string();
        for arg in &node.sig.inputs {
            if let syn::FnArg::Typed(arg) = arg {
                mask_pattern(&arg.pat, &mut self.local);
            }
        }
        visit::visit_impl_item_fn(self, node);
        self.function = old;
        self.local = saved;
    }
    fn visit_item_mod(&mut self, node: &'a syn::ItemMod) {
        let saved = self.local.clone();
        // Modules have independent lexical scopes. In particular, an import
        // in this module must never inherit a same-spelled parent constant.
        self.local.clear();
        if let Some((_, items)) = &node.content {
            self.items_in(items);
        }
        visit::visit_item_mod(self, node);
        self.local = saved;
    }
    fn visit_expr_method_call(&mut self, node: &'a syn::ExprMethodCall) {
        // Rust evaluates the receiver before the arguments, then arguments
        // left-to-right. Visit side effects in that same order.
        self.visit_expr(&node.receiver);
        // This identically named API counts USB disconnects, not bus drops.
        if self.path == "crates/selftest/src/mic.rs"
            && node.method == "drops"
            && expr_key(&node.receiver) == "records"
        {
            self.evaluate_arguments(&node.args, &[], 0);
            return;
        }
        // This is a settings-schema lookup, not Bus::declaration.
        if self.path == "crates/settings/src/model.rs"
            && node.method == "declaration"
            && ["catalog", "self.catalog"].contains(&expr_key(&node.receiver).as_str())
        {
            self.evaluate_arguments(&node.args, &[], 0);
            return;
        }
        let method = node.method.to_string();
        let roles = arguments(&method);
        let resolved = self.evaluate_arguments(&node.args, roles, 0);
        if !roles.is_empty() {
            self.check(&method, &node.args.iter().collect::<Vec<_>>(), &resolved, 0);
        }
        if ![
            "as_str",
            "to_string",
            "to_owned",
            "clone",
            "into",
            "iter",
            "repeat",
            "load",
            "fetch_add",
        ]
        .contains(&method.as_str())
        {
            self.invalidate(&node.receiver);
        }
    }
    fn visit_expr_call(&mut self, node: &'a syn::ExprCall) {
        self.visit_expr(&node.func);
        let mut recognized = None;
        if let Expr::Path(p) = node.func.as_ref() {
            let short = p
                .path
                .segments
                .iter()
                .rev()
                .take(2)
                .map(|s| s.ident.to_string())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("::");
            // Bare functions and local closures can share Bus method names
            // without sharing their argument roles. Only registered qualified
            // forwarding APIs are recognized here; their bodies are visited.
            if short.contains("::") && !arguments(&short).is_empty() {
                recognized = Some((short, 0));
            }
            if p.path
                .segments
                .iter()
                .rev()
                .nth(1)
                .is_some_and(|s| s.ident == "Bus")
                && let Some(last) = p.path.segments.last()
            {
                recognized = Some((last.ident.to_string(), 1));
            }
        }
        if let Some((method, shift)) = recognized {
            let roles = arguments(&method);
            let resolved = self.evaluate_arguments(&node.args, roles, shift);
            if !roles.is_empty() {
                self.check(
                    &method,
                    &node.args.iter().collect::<Vec<_>>(),
                    &resolved,
                    shift,
                );
            }
        } else {
            self.evaluate_arguments(&node.args, &[], 0);
        }
    }
    fn visit_expr_assign(&mut self, node: &'a syn::ExprAssign) {
        // Plain assignment evaluates its value before its place expression.
        // Freeze that value before either side can mutate a source alias.
        let captured = frozen_binding(&node.right, &self.local, self.constants);
        self.visit_expr(&node.right);
        self.visit_expr(&node.left);
        assign_value(&node.left, &captured, &mut self.local, self.constants);
    }
    fn visit_expr_binary(&mut self, node: &'a syn::ExprBinary) {
        visit::visit_expr_binary(self, node);
        if matches!(
            node.op,
            syn::BinOp::AddAssign(_)
                | syn::BinOp::SubAssign(_)
                | syn::BinOp::MulAssign(_)
                | syn::BinOp::DivAssign(_)
                | syn::BinOp::RemAssign(_)
                | syn::BinOp::BitXorAssign(_)
                | syn::BinOp::BitAndAssign(_)
                | syn::BinOp::BitOrAssign(_)
                | syn::BinOp::ShlAssign(_)
                | syn::BinOp::ShrAssign(_)
        ) {
            self.invalidate(&node.left);
            // Compound assignment order depends on primitive versus trait
            // semantics. Without type resolution, invalidate affected locals.
            let block = syn::Block {
                brace_token: Default::default(),
                stmts: vec![syn::Stmt::Expr(Expr::Binary(node.clone()), None)],
            };
            for name in possibly_mutated(&block) {
                self.local.insert(name, Expr::Verbatim(Default::default()));
            }
        }
    }
    fn visit_expr_reference(&mut self, node: &'a syn::ExprReference) {
        visit::visit_expr_reference(self, node);
        if node.mutability.is_some() {
            self.invalidate(&node.expr);
        }
    }
    fn visit_macro(&mut self, node: &'a syn::Macro) {
        if node.path.is_ident("format") {
            if let Ok(parts) = node.parse_body_with(
                syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated,
            ) {
                for part in parts.iter().skip(1) {
                    match part {
                        Expr::Assign(named) => self.visit_expr(&named.right),
                        _ => self.visit_expr(part),
                    }
                }
            }
            return;
        }
        // Assertions and macro bodies can contain calls. Parse their token trees
        // recursively rather than treating a macro invocation as opaque text.
        scan_tokens(self, node.tokens.clone());
    }
}
fn scan_tokens(scan: &mut Scan<'_>, tokens: proc_macro2::TokenStream) {
    use proc_macro2::TokenTree;
    if let Ok(expr) = syn::parse2::<Expr>(tokens.clone()) {
        scan.visit_expr(&expr);
        return;
    }
    if let Ok(args) = syn::parse::Parser::parse2(
        syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated,
        tokens.clone(),
    ) {
        for expr in args {
            scan.visit_expr(&expr);
        }
        return;
    }
    for token in tokens {
        if let TokenTree::Group(group) = token {
            scan_tokens(scan, group.stream());
        }
    }
}
fn rust_files(root: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            rust_files(&entry.path(), out)?;
        } else if kind.is_file() && entry.path().extension().is_some_and(|s| s == "rs") {
            out.push(entry.path());
        }
    }
    Ok(())
}
fn run(root: &Path, inventory: bool) -> Result<bool, Box<dyn std::error::Error>> {
    let mut paths = Vec::new();
    rust_files(&root.join("crates"), &mut paths)?;
    paths.sort();
    if paths.is_empty() {
        return Err("no crate Rust sources found".into());
    }
    let mut constants = Constants::default();
    for path in &paths {
        let relative = path.strip_prefix(root.join("crates"))?;
        let mut pieces = relative
            .components()
            .map(|s| s.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let krate = pieces.remove(0).replace('-', "_");
        if pieces.first().is_some_and(|s| s == "src") {
            pieces.remove(0);
        }
        if let Some(last) = pieces.last_mut() {
            *last = last.trim_end_matches(".rs").to_owned();
        }
        if pieces
            .last()
            .is_some_and(|s| ["lib", "main", "mod"].contains(&s.as_str()))
        {
            pieces.pop();
        }
        constants.module = format!(
            "lamp_{krate}{}",
            if pieces.is_empty() {
                String::new()
            } else {
                format!("::{}", pieces.join("::"))
            }
        );
        let text = fs::read_to_string(path)?;
        let parsed = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        constants.visit_file(&parsed);
    }
    let mut count = 0;
    let mut rejected = 0;
    let mut unknown = 0;
    let mut checked = 0;
    let mut expected = 0;
    for path in &paths {
        let text = fs::read_to_string(path)?;
        let parsed = syn::parse_file(&text)?;
        let mut scan = Scan {
            constants: &constants,
            local: Bindings::new(),
            path: path.strip_prefix(root)?.display().to_string(),
            function: String::new(),
            findings: Vec::new(),
            calls: 0,
        };
        scan.visit_file(&parsed);
        count += scan.calls;
        for f in scan.findings {
            let negative = f.error.is_some() && expected_refusal(&f);
            if f.value.is_none() {
                unknown += 1;
            } else {
                checked += 1;
            }
            if negative {
                expected += 1;
            }
            if f.error.is_some() && !negative {
                rejected += 1;
            }
            if inventory || (f.error.is_some() && !negative) {
                println!(
                    "{}:{}\t{}\t{}\t{:?}\t{}\t{:?}\t{}",
                    f.path,
                    f.line,
                    f.function,
                    f.method,
                    f.role,
                    if negative {
                        "EXPECTED_REFUSAL"
                    } else if f.error.is_some() {
                        "REJECT"
                    } else if f.value.is_none() {
                        "DYNAMIC"
                    } else {
                        "OK"
                    },
                    f.value.as_deref().unwrap_or(&f.expression),
                    f.error.unwrap_or_default()
                );
            }
        }
    }
    eprintln!(
        "{} Rust files; {count} candidate API calls; {checked} resolved name values; {unknown} unresolved expressions; {expected} expected negative-fixture refusals; {rejected} unexpected refused values",
        paths.len()
    );
    Ok(rejected == 0)
}
fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let root = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let inventory = args.next().as_deref() == Some("--inventory");
    match run(&root, inventory) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("bus-name-check: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(text: &str, path: &str) -> Vec<Finding> {
        let file = syn::parse_file(text).unwrap();
        let mut constants = Constants::default();
        constants.visit_file(&file);
        let mut scan = Scan {
            constants: &constants,
            local: Bindings::new(),
            path: path.to_owned(),
            function: String::new(),
            findings: Vec::new(),
            calls: 0,
        };
        scan.visit_file(&file);
        scan.findings
    }
    fn failures(text: &str) -> Vec<Finding> {
        scan(text, "crates/fixture/src/lib.rs")
            .into_iter()
            .filter(|f| f.error.is_some() && !expected_refusal(f))
            .collect()
    }
    #[test]
    fn historical_voice_names_fail_through_literal_and_constant() {
        let bad = failures(
            r#"const SUBSCRIBER: &str = "second-name-steps";
        fn on(bus: Bus) {bus.subscribe_typed("name/steps",SUBSCRIBER,"lamp_msgs/NameHeard");}
        fn bright(bus: Bus) {bus.subscribe_typed("name/steps","voice-name-bright","lamp_msgs/NameHeard");}"#,
        );
        assert_eq!(bad.len(), 2);
        assert!(bad.iter().all(|f| f.role == Role::Subscriber));
    }
    #[test]
    fn escaped_and_raw_strings_use_decoded_rust_values() {
        let bad = failures(
            r##"fn f(bus: Bus) {bus.subscribe("voice/state",r#"bad-name"#); bus.publisher("voice/state",kind,"bad\u{2d}source");}"##,
        );
        assert_eq!(
            bad.iter()
                .filter_map(|f| f.value.as_deref())
                .collect::<Vec<_>>(),
            ["bad-name", "bad-source"]
        );
    }
    #[test]
    fn names_are_not_collected_from_comments_or_unrelated_strings() {
        assert!(failures(r#"// bus.subscribe("bad-topic","bad-name");
        fn f(bus: Bus) {let note="bus.subscribe(\"bad-topic\",\"bad-name\")"; bus.subscribe("voice/state","voice");}"#).is_empty());
    }
    #[test]
    fn every_bus_constructor_variant_checks_the_right_argument() {
        let bad = failures(
            r#"fn f(bus: Bus) {
        bus.subscribe("bad.topic","good");bus.subscribe_typed("good/topic","bad-name","lamp_msgs/Good");
        bus.publisher("good/topic",kind,"BadSource");bus.publisher_declared("good/topic",decl,"bad-source");
        bus.publisher_with_cadence_clock("good/topic",kind,"bad-source",clock);
        bus.publisher_declared_with_cadence_clock("good/topic",decl,"bad-source",clock);
        Bus::subscribe(&bus,"good/topic","bad-name");}"#,
        );
        assert_eq!(bad.len(), 7);
    }
    #[test]
    fn bare_functions_and_closures_are_not_bus_methods() {
        let bad = failures(
            r#"fn f(bus: Bus) {
            let subscribe = |topic, kind| bus.subscribe_typed(topic, "good", kind);
            subscribe("voice/state", "lamp_msgs/VoiceState");
            declaration("bad.setting");
            subscribe({bus.latest("nested.bad"); "voice/state"}, "lamp_msgs/Speech");
            }"#,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].value.as_deref(), Some("nested.bad"));
    }
    #[test]
    fn topic_readers_and_reserved_components_are_checked() {
        let bad = failures(
            r#"fn f(bus: Bus) {bus.latest("a/subs");bus.declaration("a/latest");bus.publishers("a/pubs");bus.drops("a/declaration");bus.subscribers("a//b");}"#,
        );
        assert_eq!(bad.len(), 5);
        assert!(bad.iter().all(|f| f.role == Role::Topic));
    }
    #[test]
    fn local_aliases_keep_their_value_when_the_original_is_reassigned() {
        let bad = failures(
            r#"fn f(bus: Bus) {let mut name="bad-name";let saved=name;name="good";bus.subscribe("voice/state",saved);bus.subscribe("voice/state",name);}"#,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].value.as_deref(), Some("bad-name"));
    }
    #[test]
    fn reassignment_and_lexical_shadowing_are_seen() {
        let bad = failures(
            r#"fn f(bus: Bus) {let mut name="good";name="bad-name";bus.subscribe("voice/state",name);{let name="good";bus.subscribe("voice/state",name);}}"#,
        );
        assert_eq!(bad.len(), 1);
    }
    #[test]
    fn tuple_loop_roles_and_constants_declared_later_are_resolved() {
        let bad = failures(
            r#"fn f(bus:Bus){for (topic,source) in [("bad.topic","good"),("good/topic","BadSource")] {bus.publisher(topic,kind,source);}bus.subscribe("voice/state",LATER);}const LATER:&str="bad-name";"#,
        );
        assert_eq!(bad.len(), 3);
    }
    #[test]
    fn all_cfg_branches_and_assertion_bodies_are_checked() {
        let bad = failures(
            r#"#[cfg(target_os="linux")] fn f(bus:Bus) {assert!(bus.subscribe("voice/state","bad-name").is_ok());} #[cfg(test)] mod tests {fn g(bus:Bus){bus.publisher("good/topic",kind,"bad-source");}}"#,
        );
        assert_eq!(bad.len(), 2);
    }
    #[test]
    fn maximum_unsigned_counter_exposes_overlong_generated_subscriber() {
        let bad = failures(
            r#"fn f(bus:Bus){static SEARCHES:AtomicU64=AtomicU64::new(0);let n=SEARCHES.fetch_add(1,Relaxed);bus.subscribe("voice/heard",&format!("skills_search_{n}"));}"#,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(
            bad[0].value.as_deref(),
            Some("skills_search_18446744073709551615")
        );
    }
    #[test]
    fn twelve_byte_prefix_fits_the_same_counter_bound() {
        assert!(failures(r#"fn f(bus:Bus){static SEARCHES:AtomicU64=AtomicU64::new(0);let n=SEARCHES.fetch_add(1,Relaxed);bus.subscribe("voice/heard",&format!("skills_find_{n}"));}"#).is_empty());
    }
    #[test]
    fn concat_repeat_and_limits_reach_the_product_validator() {
        let bad = failures(
            r#"fn f(bus:Bus){bus.subscribe("voice/state",concat!("bad","-name"));bus.publisher(&"x".repeat(97),kind,"good");bus.subscribe("voice/state",&"n".repeat(33));}"#,
        );
        assert_eq!(bad.len(), 3);
    }
    #[test]
    fn arbitrary_parameters_remain_unresolved_even_with_a_same_named_constant() {
        let findings = scan(
            r#"const NAME:&str="good";fn f(bus:Bus,NAME:&str){bus.subscribe("voice/state",NAME);}"#,
            "crates/fixture/src/lib.rs",
        );
        let names = findings
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(names[0].value.is_none());
    }
    #[test]
    fn logger_wrapper_checks_the_source_and_not_the_bus_argument() {
        let bad = failures(r#"fn f(bus:Bus){Logger::start(&bus,"Bad Part");}"#);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].role, Role::Source);
    }
    #[test]
    fn historical_refusal_exception_cannot_hide_a_new_name_or_a_production_call() {
        let old = r#"fn the_old_change_name_is_refused_by_the_bus(bus:Bus){bus.subscribe("voice/state","setup-change");bus.subscribe("voice/state","other-bad");}"#;
        let cases = scan(old, "crates/setup/tests/it/bus_names.rs");
        assert_eq!(
            cases
                .iter()
                .filter(|f| f.error.is_some() && expected_refusal(f))
                .count(),
            1
        );
        assert_eq!(
            cases
                .iter()
                .filter(|f| f.error.is_some() && !expected_refusal(f))
                .count(),
            1
        );
        assert_eq!(failures(old).len(), 2);
    }
    #[test]
    fn nested_assignments_and_branch_joins_do_not_restore_stale_names() {
        let bad = failures(
            r#"fn f(bus:Bus, flag:bool) {
            let mut name="good"; {name="bad-nested";} bus.subscribe("voice/state",name);
            let mut other="good"; if flag {other="bad-branch";} else {other="good";}
            bus.subscribe("voice/state",other);
        }"#,
        );
        assert_eq!(bad.len(), 2);
    }
    #[test]
    fn block_return_values_resolve_their_own_local_bindings() {
        let bad = failures(
            r#"fn f(bus:Bus, flag:bool) {
            let name="good"; let saved={let name="bad-block";name};
            bus.subscribe("voice/state",saved);
            let chosen=if flag {let name="bad-if";name} else {"good"};
            bus.subscribe("voice/state",chosen);
        }"#,
        );
        assert_eq!(bad.len(), 2);
    }
    #[test]
    fn assignment_before_a_later_shadow_does_not_restore_the_old_outer_value() {
        let found = scan(
            r#"fn f(bus:Bus) {
            let mut name="good"; {name="bad-before-shadow";let name="good";}
            bus.subscribe("voice/state",name);
        }"#,
            "crates/fixture/src/lib.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(names[0].value.is_none());
    }
    #[test]
    fn shadowing_patterns_are_unresolved_instead_of_using_outer_values() {
        let found = scan(
            r#"const name:&str="good";
            fn f(bus:Bus, (name,):(&str,)) { bus.subscribe("voice/state",name); }
            fn g(bus:Bus, input:Option<&str>) {
                let name="good";
                let call=|name:&str| {bus.subscribe("voice/state",name);};
                match input {Some(name)=>{bus.subscribe("voice/state",name);},None=>{}}
                if let Some(name)=input {bus.subscribe("voice/state",name);}
            }"#,
            "crates/fixture/src/lib.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 4);
        assert!(names.iter().all(|f| f.value.is_none()));
    }
    #[test]
    fn format_positions_and_explicit_named_values_are_real_arguments() {
        let found = scan(
            r#"fn f(bus:Bus) {
            let n="good";
            bus.subscribe("voice/state",&format!("x{0}","bad-position"));
            bus.subscribe("voice/state",&format!("x{n}",n="bad-named"));
            bus.subscribe("voice/state",n);
        }"#,
            "crates/fixture/src/lib.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.iter().filter(|f| f.error.is_some()).count(), 2);
        assert_eq!(names.last().unwrap().value.as_deref(), Some("good"));
    }
    #[test]
    fn finite_tuple_constants_and_array_mutations_keep_refused_values() {
        let bad = failures(
            r#"const PAIRS:[(&str,&str);1]=[("bad.topic","bad-source")];
            fn f(bus:Bus) {
                let topic="good/topic";let source="good";
                for (topic,source) in PAIRS {bus.publisher(topic,kind,source);}
                let pairs=[("other.bad","good")];
                for (topic,source) in pairs {bus.publisher(topic,kind,source);}
                let mut names=["good"];names[0]="bad-array";
                bus.subscribe("voice/state",names[0]);
            }"#,
        );
        assert_eq!(bad.len(), 4);
    }
    #[test]
    fn unsupported_mutation_drops_the_stale_resolved_value() {
        let found = scan(
            r#"fn f(bus:Bus) {
            let mut name="good".to_string();name.push_str("-bad");bus.subscribe("voice/state",&name);
            let mut other="good".to_string();other+="-bad";bus.subscribe("voice/state",&other);
            let mut borrowed="good".to_string();mutate(&mut borrowed);bus.subscribe("voice/state",&borrowed);
        }"#,
            "crates/fixture/src/lib.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|f| f.value.is_none()));
    }
    #[test]
    fn unrelated_static_cannot_supply_a_local_counter_bound() {
        let found = scan(
            r#"mod unrelated {static COUNTER:AtomicU8=AtomicU8::new(0);}
            fn f(bus:Bus) {let COUNTER=AtomicU64::new(u64::MAX);let n=COUNTER.load(Relaxed);
            bus.subscribe("voice/state",&format!("skills_search_{n}"));}"#,
            "crates/fixture/src/lib.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(names[0].value.is_none());
    }
    #[test]
    fn non_bus_exceptions_keep_other_receivers_and_nested_bus_calls() {
        let found = scan(
            r#"fn f(bus:Bus,catalog:Catalog) {
            catalog.declaration("bad.setting");bus.declaration("bad.topic");
            catalog.declaration({bus.latest("nested.bad");"bad.setting"});
        }"#,
            "crates/settings/src/model.rs",
        );
        assert_eq!(found.iter().filter(|f| f.error.is_some()).count(), 2);
        let found = scan(
            r#"fn f(bus:Bus,records:KernelLog) {
            records.drops({bus.latest("nested.bad");"3-1.1"});
        }"#,
            "crates/selftest/src/mic.rs",
        );
        assert_eq!(found.iter().filter(|f| f.error.is_some()).count(), 1);
    }
    #[test]
    fn compiled_child_import_probe_does_not_inherit_the_parent_constant() {
        // Exact independently compiled Tests probe: runtime passes bad-name.
        let found = scan(
            r#"pub struct Bus;
const NAME: &str = "good";
mod other { pub const NAME: &str = "bad-name"; }
mod child { use super::{Bus,other::NAME}; pub fn f(bus: &Bus) { bus.subscribe("voice/state", NAME); } }
impl Bus { fn subscribe(&self, _: &str, name: &str) { assert_eq!(name, "bad-name"); } }
fn main() { child::f(&Bus); }
"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(names[0].value.is_none(), "{names:?}");
    }
    #[test]
    fn imports_mask_aliases_globs_and_later_declarations_in_each_lexical_scope() {
        let found = scan(
            r#"const NAME:&str="good";
            mod bad {pub const OTHER:&str="bad-name";pub const NAME:&str="bad-name";}
            fn block(bus:Bus) {bus.subscribe("voice/state",NAME);use bad::OTHER as NAME;}
            fn block_glob(bus:Bus) {use bad::*;bus.subscribe("voice/state",NAME);}
            mod child {use super::bad::*;fn f(bus:Bus){bus.subscribe("voice/state",NAME);}}
            mod renamed {use super::bad::{self as alias,OTHER as NAME};
                fn f(bus:Bus){bus.subscribe("voice/state",NAME);bus.subscribe("voice/state",alias::NAME);}}
            fn outer(bus:Bus){bus.subscribe("voice/state",NAME);}
        "#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 6);
        assert!(names[..5].iter().all(|f| f.value.is_none()), "{names:?}");
        assert_eq!(names[5].value.as_deref(), Some("good"));
        let found = scan(
            r#"const NAME:&str="good";mod child {const NAME:&str="bad-child";
            fn f(bus:Bus){bus.subscribe("voice/state",NAME);}}
            fn outer(bus:Bus){bus.subscribe("voice/state",NAME);}"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0].value.as_deref(), Some("bad-child"));
        assert!(names[0].error.is_some());
        assert_eq!(names[1].value.as_deref(), Some("good"));
    }
    #[test]
    fn compiled_known_index_probe_checks_only_the_selected_element() {
        // Exact independently compiled Tests probe: runtime passes good.
        let source = r#"struct Bus;
impl Bus { fn subscribe(&self, _: &str, name: &str) { assert_eq!(name,"good"); } }
fn main() { let names=["bad-name", "good"]; Bus.subscribe("voice/state",names[1]); }
"#;
        let found = scan(source, "crates/fixture/src/main.rs");
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].value.as_deref(), Some("good"));
        assert!(names[0].error.is_none());
        let bad = failures(&source.replace("names[1]", "names[0]"));
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].value.as_deref(), Some("bad-name"));
    }
    #[test]
    fn index_aliases_nested_arrays_and_tuple_fields_preserve_real_shape() {
        let found = scan(
            r#"const PICK:usize=1;
            fn f(bus:Bus){let index=PICK;let pairs=(["bad-unused"],["bad-name","good"]);
                let names=pairs.1;bus.subscribe("voice/state",names[index]);
                let nested=[["bad-name","good"]];bus.subscribe("voice/state",nested[0][1]);
                let mut changed=["bad-name","good"];changed[0]="good";
                bus.subscribe("voice/state",changed[0]);changed[1]="bad-changed";
                bus.subscribe("voice/state",changed[1]);}
        "#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 4);
        assert!(
            names[..3]
                .iter()
                .all(|f| f.value.as_deref() == Some("good") && f.error.is_none()),
            "{names:?}"
        );
        assert_eq!(names[3].value.as_deref(), Some("bad-changed"));
        assert!(names[3].error.is_some());
    }
    #[test]
    fn uncertain_indexes_and_flattened_value_sets_are_not_array_shapes() {
        let found = scan(
            r#"fn f(bus:Bus,index:usize,flag:bool){
            let names=["bad-name","good"];
            bus.subscribe("voice/state",names[index]);bus.subscribe("voice/state",names[2]);
            bus.subscribe("voice/state",names[-1]);
            let selected=if flag {["bad-name","good"]} else {["good","bad-name"]};
            bus.subscribe("voice/state",selected[1]);
            for row in [["bad-name","good"],["good","bad-name"]] {
                bus.subscribe("voice/state",row[1]);
            }
        }"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 5);
        assert!(names.iter().all(|f| f.value.is_none()), "{names:?}");
    }
    #[test]
    fn effects_inside_array_or_tuple_selection_are_not_certified_from_old_values() {
        // The first selection independently compiles and evaluates bad-name.
        let found = scan(
            r#"struct Bus;
            impl Bus {fn subscribe(&self,_:&str,name:&str){println!("{name}");}}
            fn main(){let mut names=["good"];
                Bus.subscribe("voice/state",names[{names[0]="bad-name";0}]);
                let mut other=["good"];
                Bus.subscribe("voice/state",({other[0]="bad-base";other})[0]);
                let mut tuple=("good",);
                Bus.subscribe("voice/state",({tuple.0="bad-tuple";tuple}).0);
            }"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|f| f.value.is_none()), "{names:?}");
    }
    #[test]
    fn receiver_and_argument_effects_run_in_rust_evaluation_order() {
        let found = scan(
            r#"fn f(bus:Bus){
            let mut name="good";
            bus.subscribe({name="bad-name";"voice/state"},name);
            let mut receiver_name="good";
            ({receiver_name="bad-receiver";&bus}).subscribe("voice/state",receiver_name);
            let mut qualified="good";
            Bus::subscribe({qualified="bad-qualified";&bus},"voice/state",qualified);
            let mut topic="voice/state";
            bus.subscribe(topic,{topic="bad.later";"good"});
            bus.subscribe(topic,"good");
        }"#,
            "crates/fixture/src/main.rs",
        );
        let bad = found
            .iter()
            .filter(|f| f.error.is_some())
            .collect::<Vec<_>>();
        assert_eq!(bad.len(), 4, "{found:?}");
        assert_eq!(
            bad.iter()
                .filter_map(|f| f.value.as_deref())
                .collect::<Vec<_>>(),
            ["bad-name", "bad-receiver", "bad-qualified", "bad.later"]
        );
        assert!(
            found
                .iter()
                .any(|f| f.role == Role::Topic && f.value.as_deref() == Some("voice/state"))
        );
    }
    #[test]
    fn plain_assignment_evaluates_its_rhs_before_its_place() {
        let bad = failures(
            r#"fn f(bus:Bus){let mut name="good";let mut names=["unused"];
            names[{name="bad-name";0}]={name="good";"unused"};
            bus.subscribe("voice/state",name);}"#,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].value.as_deref(), Some("bad-name"));
        let bad = failures(
            r#"fn f(bus:Bus){let mut original="bad-name";let mut target="good";
            target={let saved=original;original="good";saved};bus.subscribe("voice/state",target);}"#,
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].value.as_deref(), Some("bad-name"));
    }
    #[test]
    fn nested_effects_do_not_produce_values_from_stale_block_bindings() {
        let expressions = [
            r#"{let unused={n="bad-name";0};n}"#,
            r#"{other={n="bad-name";"unused"};n}"#,
            r#"if {n="bad-name";true}{n}else{n}"#,
            r#"match {n="bad-name";true}{true=>n,false=>n}"#,
            r#"[{n="bad-name";"unused"},n][1]"#,
            r#"({n="bad-name";"unused"},n).1"#,
            r#"match true {_ if {n="bad-name";true}=>n,_=>n}"#,
        ];
        for expression in expressions {
            let source = format!(
                r#"fn f(bus:Bus){{let mut n="good";let mut other="unused";
                bus.subscribe("voice/state",{expression});}}"#
            );
            let found = scan(&source, "crates/fixture/src/main.rs");
            let names = found
                .iter()
                .filter(|f| f.role == Role::Subscriber)
                .collect::<Vec<_>>();
            assert_eq!(names.len(), 1, "{expression}: {names:?}");
            assert!(names[0].value.is_none(), "{expression}: {names:?}");
        }
    }
    #[test]
    fn effectful_aggregate_initializers_do_not_refreeze_after_later_elements() {
        let found = scan(
            r#"fn f(bus:Bus){let mut n="bad-name";
            let names=[n,{n="good";"unused"}];bus.subscribe("voice/state",names[0]);
            n="bad-name";let tuple=(n,{n="good";"unused"});bus.subscribe("voice/state",tuple.0);
        }"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2);
        assert!(names.iter().all(|f| f.value.is_none()), "{names:?}");
    }
    #[test]
    fn captured_mutation_remains_unresolved_instead_of_restoring_good() {
        let found = scan(
            r#"fn f(bus:Bus){let mut n="good";let mut change=||{n="bad-name";};
            change();bus.subscribe("voice/state",n);}"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(names[0].value.is_none(), "{names:?}");
    }
    #[test]
    fn compound_assignment_does_not_guess_primitive_or_trait_evaluation_order() {
        let found = scan(
            r#"fn f(bus:Bus){let mut n="good";let mut numbers=[0];
            numbers[{n="bad-name";0}]+={n="good";1};bus.subscribe("voice/state",n);
            let mut strings=[String::new()];n="good";
            strings[{n="good";0}]+={n="bad-name";"x"};bus.subscribe("voice/state",n);
        }"#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2);
        assert!(names.iter().all(|f| f.value.is_none()), "{names:?}");
    }
    #[test]
    fn generated_names_are_not_resolved_from_unrelated_global_spellings() {
        let sources = [
            r#"mod unrelated{pub const NAME:&str="good";}
                macro_rules! name_here {()=>{const NAME:&str="bad-name";};}
                name_here!();fn f(bus:Bus){bus.subscribe("voice/state",NAME);}"#,
            r#"mod unrelated{pub struct Name;impl Name{pub const SOURCE:&str="good";}}
                macro_rules! name_here {()=>{struct Name;impl Name{const SOURCE:&str="bad-name";}};}
                name_here!();fn f(bus:Bus){bus.subscribe("voice/state",Name::SOURCE);}"#,
            r#"fn unrelated(){const NAME:&str="good";}
                macro_rules! name_here {()=>{const NAME:&str="bad-name";};}
                name_here!();fn f(bus:Bus){bus.subscribe("voice/state",NAME);}"#,
        ];
        for source in sources {
            let found = scan(source, "crates/fixture/src/main.rs");
            let names = found
                .iter()
                .filter(|f| f.role == Role::Subscriber)
                .collect::<Vec<_>>();
            assert_eq!(names.len(), 1);
            assert!(names[0].value.is_none(), "{names:?}");
        }
    }
    #[test]
    fn namespace_registry_keeps_full_paths_and_excludes_function_local_items() {
        let file = syn::parse_file(
            r#"const NAME:&str="module";
            struct Owner;impl Owner{const NAME:&str="associated";
                fn method(){const LOCAL:&str="local";}}
            fn function(){const HIDDEN:&str="hidden";}
        "#,
        )
        .unwrap();
        let mut constants = Constants {
            module: "lamp_fixture".into(),
            ..Constants::default()
        };
        constants.visit_file(&file);
        assert_eq!(
            constants.values.keys().cloned().collect::<Vec<_>>(),
            ["lamp_fixture::NAME", "lamp_fixture::Owner::NAME"]
        );
        let local = Bindings::new();
        assert_eq!(
            values(
                &syn::parse_quote!(lamp_fixture::NAME),
                &local,
                &constants,
                0
            )
            .strings,
            BTreeSet::from(["module".to_owned()])
        );
        assert!(values(&syn::parse_quote!(NAME), &local, &constants, 0).unknown);
        assert!(values(&syn::parse_quote!(Owner::NAME), &local, &constants, 0).unknown);
    }
    #[test]
    fn duplicate_cfg_items_and_their_aliases_have_no_last_wins_value_or_bound() {
        let found = scan(
            r#"
            #[cfg(a)]const NAME:&str="bad-name";#[cfg(not(a))]const NAME:&str="good";
            const ALIAS:&str=NAME;
            fn outer(bus:Bus){bus.subscribe("voice/state",NAME);bus.subscribe("voice/state",ALIAS);}
            mod child {
                #[cfg(a)]const NAME:&str="bad-name";#[cfg(not(a))]const NAME:&str="good";
                const ALIAS:&str=NAME;fn f(bus:Bus){bus.subscribe("voice/state",ALIAS);}
            }
            fn atomic(bus:Bus){
                #[cfg(a)]static NEXT:AtomicU64=AtomicU64::new(0);
                #[cfg(not(a))]static NEXT:AtomicU8=AtomicU8::new(0);
                let n=NEXT.load(Relaxed);bus.subscribe("voice/state",&format!("skills_search_{n}"));
            }
            fn mixed(bus:Bus){
                #[cfg(a)]const NAME:&str="bad-name";#[cfg(not(a))]static NAME:&str="good";
                const ALIAS:&str=NAME;bus.subscribe("voice/state",NAME);bus.subscribe("voice/state",ALIAS);
            }
            fn statics(bus:Bus){
                #[cfg(a)]static NAME:&str="bad-name";#[cfg(not(a))]static NAME:&str="good";
                bus.subscribe("voice/state",NAME);
            }
        "#,
            "crates/fixture/src/main.rs",
        );
        let names = found
            .iter()
            .filter(|f| f.role == Role::Subscriber)
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 7);
        assert!(names.iter().all(|f| f.value.is_none()), "{names:?}");
    }
    #[test]
    fn malformed_rust_is_not_a_successful_empty_scan() {
        assert!(syn::parse_file("fn broken(").is_err());
    }
}

#[cfg(test)]
mod product_counter_regression {
    use super::*;

    #[test]
    fn actual_search_subscriber_accepts_zero_and_u64_max() {
        // Read the production expression, not another copy of its prefix.
        // This test catches a regression even if no lamp ever reaches 10^18.
        let file = syn::parse_file(include_str!("../../../crates/skills/src/main.rs")).unwrap();
        let mut constants = Constants::default();
        constants.visit_file(&file);
        let mut scan = Scan {
            constants: &constants,
            local: Bindings::new(),
            path: "crates/skills/src/main.rs".to_owned(),
            function: String::new(),
            findings: Vec::new(),
            calls: 0,
        };
        scan.visit_file(&file);
        let names = scan
            .findings
            .iter()
            .filter(|f| {
                f.function == "new"
                    && f.method == "subscribe"
                    && f.role == Role::Subscriber
                    && f.expression.contains("format!")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names.len(),
            2,
            "the search counter's two boundary values must resolve"
        );
        for name in &names {
            assert!(name.error.is_none(), "{:?}", name);
            assert!(name.value.is_some(), "counter name must resolve");
        }
        let max = names
            .iter()
            .find_map(|f| {
                f.value
                    .as_ref()
                    .filter(|v| v.ends_with(&u64::MAX.to_string()))
            })
            .unwrap();
        assert_eq!(max.len(), 32);
        assert!(
            names
                .iter()
                .any(|f| f.value.as_ref().unwrap().ends_with("_0"))
        );
    }
}
