// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The registered libraries and functions, and what each name in a library stands for.

use std::fmt;
use std::sync::{Arc, OnceLock};

use foldhash::{HashMap, HashMapExt, HashSet};

use crate::functions::{ArgType, Function};
use crate::limits::{check_library, LibraryError, Limits};
use crate::map::{Map, Str};
use crate::model::{Declaration, Library, LibraryName, Part, WidgetName};
use crate::names::{is_call_name, is_excluded_from_qualified_names, CONSTRUCTS};
use crate::standard::{media_functions, standard_functions};
use crate::value::Value;

/// What `runtimeVersion()` gives.
pub const RUNTIME_VERSION: i64 = 1;

/// Everything templates can refer to. Cloning is cheap, and a clone doesn't see later changes.
#[derive(Clone, Default)]
pub struct Registry {
    limits: Limits,
    libraries: HashMap<LibraryName, Entry>,
    /// By full name: `fmt::price`.
    host_functions: HashMap<Str, Function>,
    host_function_libraries: HashMap<LibraryName, Vec<Str>>,
    /// What each library may use. `None` is everything.
    permissions: HashMap<LibraryName, Option<Permissions>>,
    /// Whether a library that isn't in `permissions` may use nothing, instead of everything.
    is_closed: bool,
    /// How often each name was registered; local state resets when its library's changes.
    generations: HashMap<LibraryName, u64>,
    app_version: Option<Str>,
    availability: Arc<OnceLock<Unavailable>>,
}

/// What the templates of a library may use. What another component passes them as an argument is
/// always theirs to use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    /// The keys of `data` they may read.
    pub data: HashSet<Str>,
    /// The names of the events they may send.
    pub events: HashSet<Str>,
    /// The libraries they may import: building blocks, other templates and functions.
    pub imports: HashSet<Str>,
}

#[derive(Clone)]
enum Entry {
    Template(Arc<TemplateLibrary>),
    Primitive(Arc<Map<Value>>),
}

struct TemplateLibrary {
    library: Library,
    /// The first declaration of each name.
    index: HashMap<Str, usize>,
    dependencies: Dependencies,
}

impl TemplateLibrary {
    fn find(&self, name: &str) -> Option<&Arc<Declaration>> {
        self.index.get(name).map(|i| &self.library.widgets[*i])
    }

    fn exported(&self) -> impl Iterator<Item = &Str> {
        self.library
            .widgets
            .iter()
            .filter(|d| d.exported)
            .map(|d| &d.name)
    }
}

/// A name that stands for a widget.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub name: WidgetName,
    /// The template's declaration, or `None` for a primitive: a building block of the host.
    pub declaration: Option<Arc<Declaration>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnresolvedReason {
    NotFound,
    /// The name is an imported library's, and needs its qualifier.
    NotQualified,
    NotImported,
    NotExported,
}

impl UnresolvedReason {
    pub fn name(self) -> &'static str {
        match self {
            UnresolvedReason::NotFound => "notFound",
            UnresolvedReason::NotQualified => "notQualified",
            UnresolvedReason::NotImported => "notImported",
            UnresolvedReason::NotExported => "notExported",
        }
    }
}

pub type Resolution = Result<Resolved, UnresolvedReason>;

/// What a call `name(...)` in a template does.
#[derive(Clone, Debug)]
pub enum CallKind {
    /// `absent`
    Absent,
    /// `call handler {...}`
    HandlerCall,
    Widget(Resolved),
    Function(Callable),
    Unknown,
}

/// A function, found by its key: a bare standard name or a qualified host one.
#[derive(Clone, Debug)]
pub struct Callable {
    pub key: Str,
    pub function: Function,
    /// Set for the functions that ask about the registry itself.
    pub(crate) introspection: bool,
}

/// What a template library needs from the host beyond its imports.
#[derive(Clone, Debug, Default)]
pub struct Dependencies {
    /// Imports the library can do without.
    pub optional: HashSet<LibraryName>,
    pub requires: Vec<Requirement>,
    /// More needs of single components.
    pub components: Map<Vec<Requirement>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Requirement {
    Import(LibraryName),
    Widget { name: Str, arg: Option<Str> },
    Function { name: Str, arg: Option<Str> },
}

/// Whether a library or component can be used, and which of its needs aren't met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Availability {
    pub available: bool,
    pub unmet: Vec<Requirement>,
}

#[derive(Clone, Debug)]
pub struct LibraryAvailability {
    pub library: Availability,
    pub components: Vec<(Str, Availability)>,
}

#[derive(Default)]
struct Unavailable {
    libraries: HashSet<LibraryName>,
    components: HashSet<WidgetName>,
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.libraries.keys()).finish()
    }
}

/// Splits `lib::Name` into its library and the name; a bare name has no library.
pub fn split_qualified(name: &str) -> (Option<&str>, &str) {
    match name.split_once("::") {
        Some((library, name)) => (Some(library), name),
        None => (None, name),
    }
}

// Registration.
impl Registry {
    pub fn new(limits: Limits) -> Self {
        Registry {
            limits,
            ..Registry::default()
        }
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    fn changed(&mut self, library: Option<&LibraryName>) {
        if let Some(library) = library {
            *self.generations.entry(library.clone()).or_default() += 1;
        }
        self.availability = Arc::default();
    }

    /// Registers templates under `name`, replacing what it held. On an error, nothing changes.
    pub fn set_library(&mut self, name: LibraryName, library: Library) -> Result<(), LibraryError> {
        self.set_library_with(name, library, Dependencies::default())
    }

    pub fn set_library_with(
        &mut self,
        name: LibraryName,
        library: Library,
        dependencies: Dependencies,
    ) -> Result<(), LibraryError> {
        check_library(&library, &self.limits)?;
        check_dependencies(&name, &library, &dependencies).map_err(LibraryError::Invalid)?;
        let mut index = HashMap::with_capacity(library.widgets.len());
        for (i, declaration) in library.widgets.iter().enumerate() {
            index.entry(declaration.name.clone()).or_insert(i);
        }
        let entry = Entry::Template(Arc::new(TemplateLibrary {
            library,
            index,
            dependencies,
        }));
        self.libraries.insert(name.clone(), entry);
        self.changed(Some(&name));
        Ok(())
    }

    /// Registers the host's own building blocks: names, each with metadata (a map) that templates
    /// can read, such as which arguments it takes.
    pub fn set_primitives(&mut self, name: LibraryName, widgets: Map<Value>) {
        self.libraries
            .insert(name.clone(), Entry::Primitive(Arc::new(widgets)));
        self.changed(Some(&name));
    }

    /// Limits what the templates of a library may use. It stays when the library is replaced or
    /// removed, and applies to a library that is registered later.
    pub fn set_permissions(&mut self, name: LibraryName, permissions: Permissions) {
        self.permissions.insert(name, Some(permissions));
        self.changed(None);
    }

    /// Lets the templates of a library use everything, also when it is replaced.
    pub fn trust(&mut self, name: LibraryName) {
        self.permissions.insert(name, None);
        self.changed(None);
    }

    /// From now on, a library may use nothing until it is trusted or gets permissions.
    pub fn close(&mut self) {
        self.is_closed = true;
        self.changed(None);
    }

    /// `None` if the library may use everything.
    pub(crate) fn permissions(&self, library: &LibraryName) -> Option<&Permissions> {
        static NOTHING: OnceLock<Permissions> = OnceLock::new();
        match self.permissions.get(library) {
            Some(permissions) => permissions.as_ref(),
            None if self.is_closed => Some(NOTHING.get_or_init(Permissions::default)),
            None => None,
        }
    }

    /// The imports that a library asks for and may not use.
    pub(crate) fn refused_imports(&self, from: &LibraryName) -> Vec<&str> {
        let Some(permissions) = self.permissions(from) else {
            return Vec::new();
        };
        let imports = self.library(from).map_or(&[][..], |l| &l.imports);
        let refused = imports.iter().map(|i| &*i.0);
        refused
            .filter(|i| !permissions.imports.contains(*i))
            .collect()
    }

    /// False if there was no such library.
    pub fn remove_library(&mut self, name: &LibraryName) -> bool {
        if self.libraries.remove(name).is_none() {
            return false;
        }
        self.changed(Some(name));
        true
    }

    /// Registers the host's functions, callable as `library::name` where it is imported.
    pub fn set_functions(
        &mut self,
        library: LibraryName,
        functions: Map<Function>,
    ) -> Result<(), LibraryError> {
        let mut qualified = Vec::new();
        for (name, function) in functions.iter() {
            let key = format!("{library}::{name}");
            if library.0.as_ref() == "core" || !is_call_name(&key) {
                return Err(LibraryError::Invalid(format!(
                    "A host function key must be lib::name, with a library other than core and \
                     only identifiers that are not reserved words: {key}"
                )));
            }
            qualified.push((Str::from(key), function.clone()));
        }
        self.remove_function_keys(&library);
        self.host_function_libraries.insert(
            library,
            qualified.iter().map(|(key, _)| key.clone()).collect(),
        );
        self.host_functions.extend(qualified);
        self.changed(None);
        Ok(())
    }

    /// Registers one more host function, keeping the others of `library`.
    pub fn add_function(
        &mut self,
        library: LibraryName,
        name: &str,
        function: Function,
    ) -> Result<(), LibraryError> {
        let keys = self.host_function_libraries.get(&library);
        let mut functions: Map<Function> = keys
            .into_iter()
            .flatten()
            .map(|key| {
                (
                    split_qualified(key).1.into(),
                    self.host_functions[key].clone(),
                )
            })
            .collect();
        functions.insert(name.into(), function);
        self.set_functions(library, functions)
    }

    /// False if there were none.
    pub fn remove_functions(&mut self, library: &LibraryName) -> bool {
        let removed = self.remove_function_keys(library);
        if removed {
            self.changed(None);
        }
        removed
    }

    fn remove_function_keys(&mut self, library: &LibraryName) -> bool {
        let Some(keys) = self.host_function_libraries.remove(library) else {
            return false;
        };
        for key in keys {
            self.host_functions.remove(&key);
        }
        true
    }

    /// Sets what `appVersion()` gives. False if it gave that already.
    pub fn set_app_version(&mut self, version: &str) -> bool {
        if self.app_version() == version {
            return false;
        }
        self.app_version = Some(version.into());
        self.changed(None);
        true
    }

    pub fn app_version(&self) -> &str {
        self.app_version.as_deref().unwrap_or("")
    }

    /// Changes whenever `library` is registered again.
    pub fn generation(&self, library: &LibraryName) -> u64 {
        self.generations.get(library).copied().unwrap_or(0)
    }

    pub fn library(&self, name: &LibraryName) -> Option<&Library> {
        match self.libraries.get(name)? {
            Entry::Template(t) => Some(&t.library),
            Entry::Primitive(_) => None,
        }
    }
}

fn check_dependencies(
    name: &LibraryName,
    library: &Library,
    dependencies: &Dependencies,
) -> Result<(), String> {
    for optional in &dependencies.optional {
        if !library.imports.contains(optional) {
            return Err(format!(
                "An optional library must be an import of the library: {optional}"
            ));
        }
    }
    for component in dependencies.components.keys() {
        if !library
            .widgets
            .iter()
            .any(|d| d.exported && d.name == *component)
        {
            return Err(format!(
                "Requirements can only be declared for an exported declaration: {component}"
            ));
        }
    }
    let all = dependencies.components.values().flatten();
    for requirement in dependencies.requires.iter().chain(all) {
        if let Requirement::Widget { name: widget, .. } = requirement {
            if split_qualified(widget).0 == Some(&name.0) {
                return Err(format!(
                    "A widget requirement cannot name the library itself: {widget}"
                ));
            }
        }
    }
    Ok(())
}

// Names.
impl Registry {
    /// The imports of a library that it may use.
    fn imports(&self, from: &LibraryName) -> impl Iterator<Item = &LibraryName> + Clone {
        let permissions = self.permissions(from);
        let imports = self.library(from).map_or(&[][..], |l| &l.imports);
        imports
            .iter()
            .filter(move |i| permissions.is_none_or(|p| p.imports.contains(&i.0)))
    }

    /// The widget `name` stands for in `from`. Inside the body of `excluding`, that name skips the
    /// library's own declaration, so that `widget Button = Button(...)` wraps core's.
    pub fn resolve(&self, from: &LibraryName, name: &str, excluding: Option<&str>) -> Resolution {
        self.resolve_in(from, name, excluding, true)
    }

    /// Like `resolve`, without the library's own declarations.
    pub fn resolve_imported(&self, from: &LibraryName, name: &str) -> Resolution {
        self.resolve_in(from, name, None, false)
    }

    fn resolve_in(
        &self,
        from: &LibraryName,
        name: &str,
        excluding: Option<&str>,
        own: bool,
    ) -> Resolution {
        use UnresolvedReason::*;
        let (qualifier, bare) = split_qualified(name);
        if CONSTRUCTS.contains(&bare) {
            return Err(NotFound);
        }
        let is_primitive = matches!(self.libraries.get(from), Some(Entry::Primitive(_)));
        if let Some(qualifier) = qualifier {
            let own_library = qualifier == &*from.0;
            let import = self.imports(from).find(|i| &*i.0 == qualifier);
            let library = match import {
                Some(import) => import,
                None if own_library => from,
                None => return Err(NotImported),
            };
            if own_library && !own && !is_primitive {
                return Err(NotFound);
            }
            return self
                .look_up(library, bare, from, excluding)
                .unwrap_or(Err(NotFound));
        }
        if is_primitive {
            return self
                .look_up(from, bare, from, None)
                .unwrap_or(Err(NotFound));
        }
        if own {
            if let Some(found) = self.look_up(from, bare, from, excluding) {
                return found;
            }
        }
        let mut imports = self.imports(from);
        if let Some(core) = imports.clone().find(|i| &*i.0 == "core") {
            if let Some(Ok(found)) = self.look_up(core, bare, from, None) {
                return Ok(found);
            }
        }
        let elsewhere =
            imports.any(|i| i != from && matches!(self.look_up(i, bare, from, None), Some(Ok(_))));
        Err(if elsewhere { NotQualified } else { NotFound })
    }

    fn look_up(
        &self,
        library: &LibraryName,
        name: &str,
        from: &LibraryName,
        excluding: Option<&str>,
    ) -> Option<Resolution> {
        match self.libraries.get(library)? {
            Entry::Template(template) => {
                let declaration = template.find(name)?;
                if library == from {
                    if excluding == Some(name) {
                        return None;
                    }
                } else if !declaration.exported {
                    return Some(Err(UnresolvedReason::NotExported));
                }
                Some(Ok(Resolved {
                    name: WidgetName {
                        library: library.clone(),
                        widget: declaration.name.clone(),
                    },
                    declaration: Some(declaration.clone()),
                }))
            }
            Entry::Primitive(widgets) => widgets.contains_key(name).then(|| {
                Ok(Resolved {
                    name: WidgetName {
                        library: library.clone(),
                        widget: name.into(),
                    },
                    declaration: None,
                })
            }),
        }
    }

    /// The component `name` of a catalog: an exported template or a primitive.
    pub fn resolve_component(&self, catalog: &LibraryName, name: &str) -> Resolution {
        if CONSTRUCTS.contains(&name) {
            return Err(UnresolvedReason::NotFound);
        }
        // From a library that is no template library, only exported names are visible.
        let outside = LibraryName::new("");
        self.look_up(catalog, name, &outside, None)
            .unwrap_or(Err(UnresolvedReason::NotFound))
    }

    /// The key of the function that `name` calls from `from`.
    pub fn function_key(
        &self,
        from: &LibraryName,
        name: &str,
        is_registered: &dyn Fn(&str) -> bool,
    ) -> Option<Str> {
        let key = match split_qualified(name) {
            (None, bare) => bare,
            (_, bare) if bare.contains("::") => return None,
            (Some("core"), bare) if is_excluded_from_qualified_names(bare) => return None,
            (Some("core"), bare) => bare,
            (Some(library), _)
                if library == &*from.0 || self.imports(from).any(|i| &*i.0 == library) =>
            {
                name
            }
            _ => return None,
        };
        is_registered(key).then(|| key.into())
    }

    /// Every way to call one of the functions `keys` from `from`, and the key it calls.
    pub fn visible_functions(&self, from: &LibraryName, keys: &[&str]) -> Map<Str> {
        let mut names = Map::new();
        for key in keys {
            for name in [(*key).to_owned(), format!("core::{key}")] {
                if let Some(key) = self.function_key(from, &name, &|k| keys.contains(&k)) {
                    names.insert(name.into(), key);
                }
            }
        }
        names
    }

    /// Every widget name that means something in `from`, and what: for editors and tests.
    pub fn visible_names(&self, from: &LibraryName) -> Map<Resolution> {
        let mut names = Map::new();
        for scope in self.imports(from).chain([from]) {
            let declared: Vec<Str> = match self.libraries.get(scope) {
                Some(Entry::Template(t)) => {
                    t.library.widgets.iter().map(|d| d.name.clone()).collect()
                }
                Some(Entry::Primitive(p)) => p.keys().cloned().collect(),
                None => Vec::new(),
            };
            for name in declared {
                let qualified = format!("{scope}::{name}");
                names.insert(
                    qualified.as_str().into(),
                    self.resolve(from, &qualified, None),
                );
                let resolution = self.resolve(from, &name, None);
                names.insert(name, resolution);
            }
        }
        names
    }

    pub(crate) fn function(&self, from: &LibraryName, name: &str) -> Option<Callable> {
        let key = self.function_key(from, name, &|key| {
            builtin(key).is_some() || self.host_functions.contains_key(key)
        })?;
        if let Some((function, introspection)) = builtin(&key) {
            return Some(Callable {
                key,
                function: function.clone(),
                introspection,
            });
        }
        let function = self.host_functions.get(&key)?.clone();
        Some(Callable {
            key,
            function,
            introspection: false,
        })
    }

    /// What the call `name(...)` does in the body of `declaration` in `library`.
    pub fn classify(
        &self,
        name: &str,
        library: &LibraryName,
        declaration: Option<&str>,
    ) -> CallKind {
        match name {
            "absent" => return CallKind::Absent,
            "call" => return CallKind::HandlerCall,
            _ => {}
        }
        if let Ok(widget) = self.resolve(library, name, declaration) {
            return CallKind::Widget(widget);
        }
        match self.function(library, name) {
            Some(function) => CallKind::Function(function),
            None => CallKind::Unknown,
        }
    }
}

/// The functions every library can call, and whether each one asks about the registry.
fn builtin(key: &str) -> Option<(&'static Function, bool)> {
    static BUILTINS: OnceLock<HashMap<Str, (Function, bool)>> = OnceLock::new();
    let builtins = BUILTINS.get_or_init(|| {
        let entry = |(k, f): (&Str, &Function), i| (k.clone(), (f.clone(), i));
        let (standard, media, asks) = (standard_functions(), media_functions(), introspection());
        let plain = standard.iter().chain(media.iter()).map(|e| entry(e, false));
        plain.chain(asks.iter().map(|e| entry(e, true))).collect()
    });
    builtins.get(key).map(|(function, i)| (function, *i))
}

/// The signatures of the functions that `Registry::introspect` answers.
fn introspection() -> Map<Function> {
    let signature = |names: &[&str]| {
        let parameters: Vec<_> = names.iter().map(|n| (*n, ArgType::String)).collect();
        Function::new(&parameters, |_, _| Ok(Value::Missing))
    };
    [
        ("hasWidget", signature(&["name"])),
        ("hasWidgetArg", signature(&["widget", "arg"])),
        ("hasFunction", signature(&["name"])),
        ("hasFunctionArg", signature(&["function", "arg"])),
        ("hasArg", signature(&["widget", "function", "name", "arg"])),
        ("meta", signature(&["w", "f", "path"])),
        ("runtimeVersion", signature(&[])),
        ("appVersion", signature(&[])),
    ]
    .into_iter()
    .map(|(name, function)| (name.into(), function))
    .collect()
}

// What templates can ask about the host.
impl Registry {
    pub(crate) fn introspect(
        &self,
        from: &LibraryName,
        key: &str,
        arguments: &Map<Value>,
    ) -> Value {
        let text = |name: &str| match arguments.get(name) {
            Some(Value::Str(text)) => Some(&**text),
            _ => None,
        };
        let has_widget_arg = |w, a| self.has_widget_arg(from, w, a);
        let has_function_arg = |f, a| self.has_function_arg(from, f, a);
        Value::Bool(match key {
            "hasWidget" => {
                text("name").is_some_and(|n| self.has_widget(from, n, self.unavailable()))
            }
            "hasWidgetArg" => {
                matches!((text("widget"), text("arg")), (Some(w), Some(a)) if has_widget_arg(w, a))
            }
            "hasFunction" => text("name").is_some_and(|n| self.function(from, n).is_some()),
            "hasFunctionArg" => {
                matches!((text("function"), text("arg")), (Some(f), Some(a)) if has_function_arg(f, a))
            }
            "hasArg" => match (text("widget"), text("function"), text("name"), text("arg")) {
                (Some(w), _, _, Some(a)) => has_widget_arg(w, a),
                (_, Some(f), _, Some(a)) => has_function_arg(f, a),
                (_, _, Some(n), Some(a)) => has_widget_arg(n, a) || has_function_arg(n, a),
                _ => false,
            },
            "meta" => {
                let root = match (text("w"), text("f")) {
                    (Some(widget), _) => self.primitive_meta(from, widget),
                    (_, Some(function)) => self
                        .function(from, function)
                        .map(|f| function_meta(&f.function)),
                    _ => None,
                };
                return root.map_or(Value::Missing, |r| {
                    read_dotted(r, text("path").unwrap_or(""))
                });
            }
            "runtimeVersion" => return Value::Int(RUNTIME_VERSION),
            "appVersion" => return Value::str(self.app_version()),
            _ => return Value::Missing,
        })
    }

    /// Reads host metadata, as `maps::Map.args.zoom` does.
    pub(crate) fn read_symbol(&self, from: &LibraryName, symbol: &str, parts: &[Part]) -> Value {
        let meta = if self.resolve_imported(from, symbol).is_ok() {
            self.primitive_meta(from, symbol)
        } else {
            self.function(from, symbol)
                .map(|f| function_meta(&f.function))
        };
        meta.map_or(Value::Missing, |m| read_parts(&m, parts))
    }

    fn primitive_meta(&self, from: &LibraryName, name: &str) -> Option<Value> {
        let widget = self.resolve_imported(from, name).ok()?.name;
        match self.libraries.get(&widget.library)? {
            Entry::Primitive(widgets) => widgets.get(&widget.widget).cloned(),
            Entry::Template(_) => None,
        }
    }

    fn has_widget(&self, from: &LibraryName, name: &str, state: &Unavailable) -> bool {
        self.resolve_imported(from, name).is_ok_and(|widget| {
            widget.declaration.is_none()
                || !(state.libraries.contains(&widget.name.library)
                    || state.components.contains(&widget.name))
        })
    }

    fn has_widget_arg(&self, from: &LibraryName, widget: &str, arg: &str) -> bool {
        let path = [Part::Key("args".into()), Part::Key(arg.into())];
        let value = self
            .primitive_meta(from, widget)
            .map_or(Value::Missing, |m| read_parts(&m, &path));
        !matches!(value, Value::Missing | Value::Bool(false))
    }

    fn has_function_arg(&self, from: &LibraryName, function: &str, arg: &str) -> bool {
        self.function(from, function)
            .is_some_and(|f| f.function.has_parameter(arg))
    }
}

fn function_meta(function: &Function) -> Value {
    let parameters = function.parameters.iter();
    let args = parameters.map(|(name, _)| (name.clone(), Value::Bool(true)));
    let args = Value::map(args.collect());
    Value::map([("args".into(), args)].into_iter().collect())
}

/// Reads `parts` of `root`; what isn't there is `Missing`.
pub(crate) fn read_parts(root: &Value, parts: &[Part]) -> Value {
    let mut current = root;
    for part in parts {
        let next = match (current, part) {
            (Value::Map(map), Part::Key(key)) => map.get(key),
            (Value::List(list), Part::Index(i)) => {
                usize::try_from(*i).ok().and_then(|i| list.get(i))
            }
            _ => None,
        };
        match next {
            Some(next) => current = next,
            None => return Value::Missing,
        }
    }
    current.clone()
}

fn read_dotted(root: Value, path: &str) -> Value {
    if path.is_empty() {
        return root;
    }
    let mut current = root;
    for segment in path.split('.') {
        let is_index = segment == "0"
            || (!segment.starts_with('0') && segment.bytes().all(|b| b.is_ascii_digit()));
        let next = match &current {
            Value::Map(map) => map.get(segment).cloned(),
            Value::List(list) if is_index => segment
                .parse()
                .ok()
                .and_then(|i: usize| list.get(i).cloned()),
            _ => None,
        };
        match next {
            Some(next) => current = next,
            None => return Value::Missing,
        }
    }
    current
}

// Which libraries and components have what they need.
impl Registry {
    fn unavailable(&self) -> &Unavailable {
        self.availability.get_or_init(|| self.compute_unavailable())
    }

    /// Marks libraries and components unavailable until nothing changes: one that is missing can
    /// make others unavailable in turn.
    fn compute_unavailable(&self) -> Unavailable {
        let mut state = Unavailable::default();
        loop {
            let mut changed = false;
            for (name, entry) in &self.libraries {
                let Entry::Template(template) = entry else {
                    continue;
                };
                if !state.libraries.contains(name)
                    && !self.library_unmet(name, template, &state).is_empty()
                {
                    changed |= state.libraries.insert(name.clone());
                }
                for component in template.exported() {
                    let full = WidgetName {
                        library: name.clone(),
                        widget: component.clone(),
                    };
                    if !state.components.contains(&full)
                        && !self
                            .component_unmet(name, template, component, &state)
                            .is_empty()
                    {
                        changed |= state.components.insert(full);
                    }
                }
            }
            if !changed {
                return state;
            }
        }
    }

    fn library_unmet(
        &self,
        name: &LibraryName,
        template: &TemplateLibrary,
        state: &Unavailable,
    ) -> Vec<Requirement> {
        let mut unmet: Vec<Requirement> = Vec::new();
        for import in &template.library.imports {
            let requirement = Requirement::Import(import.clone());
            let usable = self.provides(import, state)
                && self
                    .permissions(name)
                    .is_none_or(|p| p.imports.contains(&import.0));
            if !template.dependencies.optional.contains(import)
                && !usable
                && !unmet.contains(&requirement)
            {
                unmet.push(requirement);
            }
        }
        let requires = template.dependencies.requires.iter();
        unmet.extend(requires.filter(|r| !self.meets(name, r, state)).cloned());
        unmet
    }

    fn component_unmet(
        &self,
        name: &LibraryName,
        template: &TemplateLibrary,
        component: &str,
        state: &Unavailable,
    ) -> Vec<Requirement> {
        let requirements = template.dependencies.components.get(component);
        let requirements = requirements.into_iter().flatten();
        requirements
            .filter(|r| !self.meets(name, r, state))
            .cloned()
            .collect()
    }

    fn provides(&self, name: &LibraryName, state: &Unavailable) -> bool {
        self.host_function_libraries.contains_key(name)
            || match self.libraries.get(name) {
                Some(Entry::Primitive(_)) => true,
                Some(Entry::Template(_)) => !state.libraries.contains(name),
                None => false,
            }
    }

    fn meets(&self, from: &LibraryName, requirement: &Requirement, state: &Unavailable) -> bool {
        match requirement {
            Requirement::Import(name) => self.provides(name, state),
            Requirement::Widget { name, arg: None } => self.has_widget(from, name, state),
            Requirement::Widget { name, arg: Some(a) } => self.has_widget_arg(from, name, a),
            Requirement::Function { name, arg: None } => self.function(from, name).is_some(),
            Requirement::Function { name, arg: Some(a) } => self.has_function_arg(from, name, a),
        }
    }

    /// Whether `name` and each of its components can be used; `None` if it isn't registered.
    pub fn availability(&self, name: &LibraryName) -> Option<LibraryAvailability> {
        let available = Availability {
            available: true,
            unmet: Vec::new(),
        };
        match self.libraries.get(name)? {
            Entry::Primitive(widgets) => Some(LibraryAvailability {
                library: available.clone(),
                components: widgets
                    .keys()
                    .map(|k| (k.clone(), available.clone()))
                    .collect(),
            }),
            Entry::Template(template) => {
                let state = self.unavailable();
                let unmet = self.library_unmet(name, template, state);
                let library = Availability {
                    available: unmet.is_empty(),
                    unmet,
                };
                let components = template.exported().map(|component| {
                    let unmet = self.component_unmet(name, template, component, state);
                    let availability = Availability {
                        available: library.available && unmet.is_empty(),
                        unmet,
                    };
                    (component.clone(), availability)
                });
                let components = components.collect();
                Some(LibraryAvailability {
                    library,
                    components,
                })
            }
        }
    }
}
