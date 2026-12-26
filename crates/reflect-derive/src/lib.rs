//! `Reflect`, `Component` and `Key`. The generated code stays small: it lists the fields, and
//! `agentengine-reflect` does the work with them.
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, Generics, Lit, Result, Type, parse_macro_input};

/// Makes a struct or an enum readable, writable, hashable and savable by name.
#[proc_macro_derive(Reflect, attributes(reflect, default))]
pub fn reflect(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input).unwrap_or_else(Error::into_compile_error).into()
}

/// Gives a `Reflect` type a name, so that entities of a world can carry it.
#[proc_macro_derive(Component, attributes(component))]
pub fn component(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    name_component(&input).unwrap_or_else(Error::into_compile_error).into()
}

/// Lets an enum without data be the key of a map.
#[proc_macro_derive(Key)]
pub fn key(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_key(&input).unwrap_or_else(Error::into_compile_error).into()
}

/// The crate as the caller can reach it: directly, or through `agentengine` or `agentengine-game`.
fn root() -> TokenStream {
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let manifest = std::fs::read_to_string(std::path::Path::new(&folder).join("Cargo.toml")).unwrap_or_default();
    let mut umbrella = None;
    for line in manifest.lines().map(str::trim) {
        let key = line.split(['=', '.']).next().unwrap_or_default().trim().trim_matches('"');
        if key == "agentengine-reflect" || line == "name = \"agentengine-reflect\"" {
            return quote!(::agentengine_reflect);
        }
        if key == "agentengine" || line.contains("package = \"agentengine\"") {
            umbrella = Some(key.replace('-', "_"));
        }
        if key == "agentengine-game" && umbrella.is_none() {
            umbrella = Some("agentengine_game".into());
        }
    }
    let name = format_ident!("{}", umbrella.unwrap_or_else(|| "agentengine".into()));
    quote!(::#name::reflect)
}

fn snake(name: &str) -> String {
    let letters: Vec<char> = name.trim_start_matches("r#").chars().collect();
    let mut out = String::new();
    for (i, c) in letters.iter().enumerate() {
        if c.is_uppercase() {
            // `HttpServer` and `HTTPServer` both become `http_server`.
            let after_small = i > 0 && !letters[i - 1].is_uppercase() && letters[i - 1] != '_';
            let before_small =
                i > 0 && letters[i - 1].is_uppercase() && letters.get(i + 1).is_some_and(|n| n.is_lowercase());
            if after_small || before_small {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(*c);
        }
    }
    out
}

/// The comment without its examples in Rust, which are for code and not for data.
fn doc(attributes: &[Attribute]) -> String {
    let mut lines = Vec::new();
    let mut code = false;
    for attribute in attributes.iter().filter(|a| a.path().is_ident("doc")) {
        if let syn::Meta::NameValue(pair) = &attribute.meta {
            if let Expr::Lit(syn::ExprLit { lit: Lit::Str(text), .. }) = &pair.value {
                let text = text.value();
                let line = text.strip_prefix(' ').unwrap_or(&text).trim_end();
                let fence = line.strip_prefix("```");
                if fence.is_some_and(|kind| code || matches!(kind, "" | "rust" | "no_run") && !open(&lines)) {
                    code = !code;
                } else if !code {
                    lines.push(line.to_owned());
                }
            }
        }
    }
    lines.join("\n").trim().to_owned()
}

/// Whether these end within an example of another language.
fn open(lines: &[String]) -> bool {
    !lines.iter().filter(|line| line.starts_with("```")).count().is_multiple_of(2)
}

#[derive(Default)]
struct Options {
    skip: bool,
    transient: bool,
    /// It changes by itself, so its default says something too.
    live: bool,
    /// Only the code itself needs it.
    memory: bool,
    /// It came later. While it has its default it is neither hashed nor saved.
    added: bool,
    /// `Some(None)` is a bare `default`.
    default: Option<Option<Expr>>,
    min: Option<Expr>,
    max: Option<Expr>,
    was: Vec<String>,
    /// Another way to write it, an `Also`.
    also: Option<Expr>,
    name: Option<String>,
    /// The field that a text alone stands for.
    text: Option<String>,
    /// A function that looks at what was read.
    check: Option<Expr>,
}

fn options(attributes: &[Attribute], allowed: &[&str]) -> Result<Options> {
    let mut found = Options::default();
    for attribute in attributes.iter().filter(|a| a.path().is_ident("reflect")) {
        attribute.parse_nested_meta(|meta| {
            let key = meta.path.get_ident().map(ToString::to_string).unwrap_or_default();
            if !allowed.contains(&key.as_str()) {
                return Err(meta.error(format!("`reflect` has no `{key}` here, use one of: {}", allowed.join(", "))));
            }
            let text = |meta: &syn::meta::ParseNestedMeta<'_>| meta.value()?.parse::<syn::LitStr>().map(|t| t.value());
            match key.as_str() {
                "skip" => found.skip = true,
                "transient" => found.transient = true,
                "live" => found.live = true,
                "memory" => found.memory = true,
                "added" => found.added = true,
                "default" => {
                    let given = meta.input.peek(syn::Token![=]);
                    found.default = Some(if given { Some(meta.value()?.parse()?) } else { None });
                }
                "min" => found.min = Some(meta.value()?.parse()?),
                "max" => found.max = Some(meta.value()?.parse()?),
                "was" => found.was.push(text(&meta)?),
                "also" => found.also = Some(meta.value()?.parse()?),
                "text" => found.text = Some(text(&meta)?),
                "check" => found.check = Some(meta.value()?.parse()?),
                _ => found.name = Some(text(&meta)?),
            }
            Ok(())
        })?;
    }
    Ok(found)
}

struct Field {
    /// How the code reaches it: `name` or `0`.
    member: syn::Member,
    /// The variable that holds it.
    held: syn::Ident,
    key: String,
    kind: Type,
    doc: String,
    options: Options,
}

fn fields(fields: &Fields) -> Result<Vec<Field>> {
    let mut list = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let known = ["skip", "transient", "live", "memory", "added", "default", "min", "max", "was", "also"];
        let options = options(&field.attrs, &known)?;
        let key =
            field.ident.as_ref().map_or_else(|| i.to_string(), |n| n.to_string().trim_start_matches("r#").to_owned());
        list.push(Field {
            member: field.ident.clone().map_or_else(|| syn::Member::from(i), syn::Member::from),
            held: format_ident!("field_{}", i),
            key,
            kind: field.ty.clone(),
            doc: doc(&field.attrs),
            options,
        });
    }
    Ok(list)
}

/// A struct or a variant with its fields.
struct Shape {
    fields: Vec<Field>,
    /// Without names.
    list: bool,
    /// One field without a name stands for the whole.
    bare: bool,
    /// Missing fields come from the `Default` of the struct.
    whole_default: bool,
}

impl Shape {
    fn new(source: &Fields, whole_default: bool) -> Result<Self> {
        let list = matches!(source, Fields::Unnamed(_));
        let fields = fields(source)?;
        let bare = list && fields.len() == 1;
        if bare && fields[0].options.skip {
            return Err(Error::new_spanned(source, "the only field cannot be skipped"));
        }
        if bare && fields[0].options.added {
            return Err(Error::new_spanned(source, "the only field cannot have been `added`"));
        }
        Ok(Self { fields, list, bare, whole_default })
    }

    fn seen(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(|f| !f.options.skip)
    }

    /// `{ a: field_0, b: field_1 }`, for a pattern as well as for a value.
    fn braces(&self) -> TokenStream {
        let pairs = self.fields.iter().map(|f| {
            let (member, held) = (&f.member, &f.held);
            quote!(#member: #held)
        });
        quote!({ #(#pairs),* })
    }

    fn known(&self) -> TokenStream {
        let keys = self.seen().map(|f| &f.key);
        let also = self.also().map(|(_, also)| also);
        quote!(&[#(#keys,)* #((#also).key),*])
    }
    /// The fields that can be written in another way.
    fn also(&self) -> impl Iterator<Item = (&Field, &Expr)> {
        self.seen().filter_map(|f| Some((f, f.options.also.as_ref()?)))
    }

    /// Statements that call `visit` for every field.
    fn each(&self, root: &TokenStream) -> TokenStream {
        let whole = self.whole_default.then(|| quote!(let whole = <Self as ::core::default::Default>::default();));
        let whole = whole.filter(|_| self.seen().any(|f| f.options.added));
        let parts = self.seen().map(|f| {
            let (key, held, kind) = (&f.key, &f.held, &f.kind);
            let saved = match (f.options.transient, f.options.added) {
                (true, _) => quote!(false),
                (false, false) => quote!(true),
                (false, true) => {
                    let missing = self.missing(root, f);
                    quote!({
                        let missing: Option<#kind> = #missing;
                        #root::says_something(#held, missing.as_ref().map(|v| v as &dyn #root::Reflect))
                    })
                }
            };
            quote!(visit(#root::Part { key: #key, item: #held, saved: #saved });)
        });
        quote!(let strict = false; #whole #(#parts)*)
    }

    fn group(&self, root: &TokenStream) -> TokenStream {
        let list = self.list;
        let parts = self.seen().map(|f| {
            let (key, held, saved) = (&f.key, &f.held, !f.options.transient);
            quote!(#root::Part { key: #key, item: #held, saved: #saved })
        });
        quote!(#root::Group { list: #list, parts: &[#(#parts),*] })
    }

    /// Change the held fields.
    fn set(&self, root: &TokenStream, name: &str) -> TokenStream {
        if self.bare {
            let (held, range) = (&self.fields[0].held, self.range(root, &self.fields[0]));
            return quote!(#root::Reflect::set_at(#held, path, value, reader); #range;);
        }
        let (known, list) = (self.known(), self.list);
        let arms = self.seen().map(|f| {
            let (key, held, range) = (&f.key, &f.held, self.range(root, f));
            quote!(#key => {
                reader.within(#key, |reader| {
                    #root::Reflect::set_at(#held, path, value, reader);
                    #range;
                });
                true
            })
        });
        let twice = self.also().map(|(f, also)| {
            let key = &f.key;
            quote!(if path.is_empty() && !(#also).alone(#key, value, reader) { return; })
        });
        let others = self.also().map(|(f, also)| {
            let held = &f.held;
            quote!(key if key == (#also).key => { (#also).set(#held, path, value, reader); true })
        });
        quote! {
            #(#twice)*
            reader.fields(#name, #known, #list, path, value, &mut |key, path, value, reader| {
                match key { #(#arms)* #(#others)* _ => false }
            });
        }
    }

    fn range(&self, _root: &TokenStream, field: &Field) -> TokenStream {
        let (held, limit) = (&field.held, |e: &Option<Expr>| match e {
            Some(e) => quote!(Some((#e) as f64)),
            None => quote!(None),
        });
        if field.options.min.is_none() && field.options.max.is_none() {
            return TokenStream::new();
        }
        let (min, max) = (limit(&field.options.min), limit(&field.options.max));
        quote!(reader.range(&*#held, #min, #max))
    }

    /// The value of a field that is not there, as an `Option`.
    fn missing(&self, root: &TokenStream, field: &Field) -> TokenStream {
        let (kind, member) = (&field.kind, &field.member);
        match &field.options.default {
            Some(Some(value)) => quote!(Some(#root::given::<#kind>(#value))),
            Some(None) => quote!(Some(<#kind as ::core::default::Default>::default())),
            None if self.whole_default => quote!(Some(whole.#member)),
            None if field.options.skip => quote!(Some(<#kind as ::core::default::Default>::default())),
            None => quote!(<#kind as #root::Reflect>::when_absent(strict)),
        }
    }

    /// An expression of type `Option<Self>` from `value`.
    fn read(&self, root: &TokenStream, name: &str, make: &TokenStream) -> TokenStream {
        if self.bare {
            let field = &self.fields[0];
            let (kind, held, member, range) = (&field.kind, &field.held, &field.member, self.range(root, field));
            let check = (!range.is_empty()).then(|| quote!(.filter(|#held| #range)));
            return quote!(<#kind as #root::Reflect>::from_value(value, reader)#check.map(|#held| #make { #member: #held }));
        }
        let whole = self.whole_default.then(|| quote!(let whole = <Self as ::core::default::Default>::default();));
        let known = self.seen().flat_map(|f| std::iter::once(&f.key).chain(&f.options.was));
        let also = self.also().map(|(_, also)| also);
        let twice = self.also().map(|(f, also)| {
            let key = &f.key;
            quote!(if !(#also).alone(#key, value, reader) { return None; })
        });
        let list = self.list;
        let reads = self.fields.iter().map(|f| {
            let (held, key, missing, was) = (&f.held, &f.key, self.missing(root, f), &f.options.was);
            if f.options.skip {
                return quote!(let #held = #missing;);
            }
            let range = self.range(root, f);
            let check = (!range.is_empty())
                .then(|| quote!(let #held = #held.filter(|#held| reader.within(#key, |reader| #range));));
            let field = quote!(reader.field(&map, #key, &[#(#was),*], || #missing));
            let field = match &f.options.also {
                Some(also) => quote!(match (#also).find(&map, reader) { Some(found) => found, None => #field }),
                None => field,
            };
            quote!(let #held = #field; #check)
        });
        let pairs = self.fields.iter().map(|f| {
            let (member, held) = (&f.member, &f.held);
            quote!(#member: #held?)
        });
        quote!({
            #(#twice)*
            let map = reader.map(#name, &[#(#known,)* #((#also).key),*], #list, value)?;
            #[allow(unused_variables)]
            let strict = reader.is_strict();
            #whole
            #(#reads)*
            Some(#make { #(#pairs),* })
        })
    }

    /// An expression of type `Option<Self>` from the held fields: what [`read`](Self::read) makes of their save.
    fn copy(&self, root: &TokenStream, make: &TokenStream) -> TokenStream {
        let parts = self.fields.iter().map(|f| {
            let (held, key) = (&f.held, &f.key);
            if !f.options.skip && !f.options.transient || self.bare {
                return quote!(let #held = #root::Reflect::copy_state(#held, reader)?;);
            }
            let missing = self.missing(root, f);
            if f.options.skip {
                return quote!(let #held = #missing?;);
            }
            quote!(let #held = reader.field(&#root::Map::new(), #key, &[], || #missing)?;)
        });
        let anew = |f: &Field| (f.options.skip || f.options.transient) && f.options.default.is_none();
        let whole = self.whole_default && !self.bare && self.fields.iter().any(anew);
        let whole = whole.then(|| quote!(let whole = <Self as ::core::default::Default>::default();));
        let braces = self.braces();
        quote!({
            let strict = reader.is_strict();
            #whole
            #(#parts)*
            Some(#make #braces)
        })
    }

    /// The whole method `hash_state`, if a field is `added`. The one of the trait does for all others.
    fn hash(&self, root: &TokenStream) -> TokenStream {
        if !self.seen().any(|f| f.options.added) {
            return TokenStream::new();
        }
        let braces = self.braces();
        let whole = self.whole_default.then(|| quote!(let whole = <Self as ::core::default::Default>::default();));
        let parts = self.seen().filter(|f| !f.options.transient).map(|f| {
            let held = &f.held;
            if !f.options.added {
                return quote!(#root::Reflect::hash_state(#held, hash););
            }
            let (kind, key, missing) = (&f.kind, &f.key, self.missing(root, f));
            quote!({
                let missing: Option<#kind> = #missing;
                #root::hash_added(#key, #held, missing.as_ref().map(|v| v as &dyn #root::Reflect), hash);
            })
        });
        quote! {
            fn hash_state(&self, hash: &mut #root::StateHash) {
                let Self #braces = self;
                let strict = false;
                #whole
                #(#parts)*
            }
        }
    }

    /// The keys of the fields that are `live`, and of those that are `memory`.
    fn roles(&self) -> [Vec<String>; 2] {
        let keys =
            |wanted: fn(&Options) -> bool| self.seen().filter(|f| wanted(&f.options)).map(|f| f.key.clone()).collect();
        [keys(|options| options.live), keys(|options| options.memory)]
    }

    fn shape(&self, root: &TokenStream) -> TokenStream {
        let whole = self.whole_default.then(|| quote!(let whole = <Self as ::core::default::Default>::default();));
        let list = self.seen().map(|f| {
            let (key, doc, kind) = (&f.key, &f.doc, &f.kind);
            let (transient, added) = (f.options.transient, f.options.added);
            let missing = self.missing(root, f);
            let limit = |e: &Option<Expr>| match e {
                Some(e) => quote!(Some((#e) as f64)),
                None => quote!(None),
            };
            let (min, max) = (limit(&f.options.min), limit(&f.options.max));
            quote!(#root::FieldShape {
                name: #key, doc: #doc, shape: <#kind as #root::Reflect>::describe(shapes),
                default: { let missing: Option<#kind> = #missing; missing.map(|v| #root::Reflect::to_value(&v)) },
                min: #min, max: #max, transient: #transient, added: #added,
            })
        });
        quote!({
            #[allow(unused_variables)]
            let strict = true;
            #whole
            vec![#(#list),*]
        })
    }
}

/// Tell the shapes which fields are `live` and which are `memory`, if there are any.
fn say_roles([live, memory]: [Vec<String>; 2]) -> TokenStream {
    if live.is_empty() && memory.is_empty() {
        return TokenStream::new();
    }
    quote!(shapes.roles(::core::any::type_name::<Self>(), &[#(#live),*], &[#(#memory),*]);)
}

fn bounded(generics: &Generics, root: &TokenStream) -> Generics {
    let mut generics = generics.clone();
    for parameter in generics.type_params_mut() {
        parameter.bounds.push(syn::parse_quote!(#root::Reflect));
    }
    generics
}

fn expand(input: &DeriveInput) -> Result<TokenStream> {
    let root = root();
    let own = options(&input.attrs, &["default", "name", "text", "check"])?;
    let title = own.name.clone().unwrap_or_else(|| input.ident.to_string());
    let about = doc(&input.attrs);
    let whole_default = own.default.is_some();
    let body = match &input.data {
        Data::Struct(data) => of_struct(&root, &title, &about, &Shape::new(&data.fields, whole_default)?, &own)?,
        Data::Enum(_) if own.text.is_some() || own.check.is_some() => {
            return Err(Error::new_spanned(&input.ident, "only a struct has `text` and `check`"));
        }
        Data::Enum(data) => of_enum(&root, &title, &about, data, whole_default)?,
        Data::Union(_) => return Err(Error::new(Span::call_site(), "a union cannot be reflected")),
    };
    let name = &input.ident;
    let generics = bounded(&input.generics, &root);
    let (with, names, filter) = generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        #[allow(clippy::all, unused_variables, unused_mut)]
        impl #with #root::Reflect for #name #names #filter { #body }
    })
}

fn of_struct(root: &TokenStream, title: &str, about: &str, shape: &Shape, own: &Options) -> Result<TokenStream> {
    let braces = shape.braces();
    let mut set = shape.set(root, title);
    let mut read = shape.read(root, title, &quote!(Self));
    if let Some(check) = &own.check {
        read = quote!({
            let made: Option<Self> = #read;
            made.inspect(|made| (#check)(made, value, reader))
        });
    }
    let mut about_text = TokenStream::new();
    if let Some(key) = &own.text {
        if shape.bare || !shape.seen().any(|field| field.key == *key) {
            return Err(Error::new(Span::call_site(), format!("there is no field `{key}` for `text`")));
        }
        read = quote!({
            let whole = value.is_string().then(|| {
                #root::Value::Object([(#key.to_owned(), value.clone())].into_iter().collect())
            });
            let value = whole.as_ref().unwrap_or(value);
            #read
        });
        // It is the whole again, and not a change of one field.
        set = quote!(
            if path.is_empty() && value.is_string() {
                if let Some(new) = <Self as #root::Reflect>::from_value(value, reader) {
                    *self = new;
                }
                return;
            }
            let Self #braces = self;
            #set
        );
        about_text = quote!(shapes.text_is(::core::any::type_name::<Self>(), #key););
    } else {
        set = quote!(let Self #braces = self; #set);
    }
    let of_self = quote!(#[allow(unused_variables)] let Self #braces = self;);
    let absent = if shape.whole_default {
        quote!(Some(<Self as ::core::default::Default>::default()))
    } else {
        quote!(Self::from_value(&#root::Value::Null, &mut #root::Reader::quiet(strict)))
    };
    let copy = shape.copy(root, &quote!(Self));
    let common = quote! {
        #[allow(unused_variables)]
        fn set_at(&mut self, path: &[&str], value: &#root::Value, reader: &mut #root::Reader) { #set }
        fn from_value(value: &#root::Value, reader: &mut #root::Reader) -> Option<Self> { #read }
        fn copy_state(&self, reader: &mut #root::Reader) -> Option<Self> { #of_self #copy }
    };
    if shape.bare {
        let (held, kind) = (&shape.fields[0].held, &shape.fields[0].kind);
        return Ok(quote! {
            #common
            fn part_kind(&self) -> #root::Kind { #of_self #root::Reflect::part_kind(#held) }
            fn to_value(&self) -> #root::Value { #of_self #root::Reflect::to_value(#held) }
            fn to_save(&self) -> #root::Value { #of_self #root::Reflect::to_save(#held) }
            fn hash_state(&self, hash: &mut #root::StateHash) { #of_self #root::Reflect::hash_state(#held, hash) }
            fn variants(&self) -> &'static [&'static str] { Self::variant_names() }
            fn variant_names() -> &'static [&'static str] { <#kind as #root::Reflect>::variant_names() }
            fn each_part(&self, visit: &mut dyn FnMut(#root::Part<'_>)) { #of_self #root::Reflect::each_part(#held, visit) }
            fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn #root::Reflect)) -> bool {
                #of_self #root::Reflect::with_part(#held, key, visit)
            }
            fn when_absent(strict: bool) -> Option<Self> {
                <#kind as #root::Reflect>::when_absent(strict).map(|v| Self { 0: v })
            }
            fn describe(shapes: &mut #root::Shapes) -> #root::Shape { <#kind as #root::Reflect>::describe(shapes) }
        });
    }
    let (each, list, fields, roles) = (shape.each(root), shape.list, shape.shape(root), say_roles(shape.roles()));
    let hash = shape.hash(root);
    let arms = shape.seen().map(|f| {
        let (key, held) = (&f.key, &f.held);
        quote!(#key => { visit(#held); true })
    });
    let others = shape.also().map(|(f, also)| {
        let held = &f.held;
        quote!(key if key == (#also).key => { visit(&(#also).shown(#held)); true })
    });
    let pairs = shape.also().map(|(f, also)| {
        let key = &f.key;
        quote!(if key == #key { return Some((#also).key); } if key == (#also).key { return Some(#key); })
    });
    let other_name = shape
        .also()
        .next()
        .map(|_| quote!(fn other_name(&self, key: &str) -> Option<&'static str> { #(#pairs)* None }));
    let ways = shape.also().map(|(f, also)| {
        let key = &f.key;
        quote!(shapes.also(::core::any::type_name::<Self>(), #key, #also);)
    });
    Ok(quote! {
        #common
        #hash
        fn part_kind(&self) -> #root::Kind { if #list { #root::Kind::List } else { #root::Kind::Object } }
        fn each_part(&self, visit: &mut dyn FnMut(#root::Part<'_>)) { #of_self #each }
        fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn #root::Reflect)) -> bool {
            #of_self
            match key { #(#arms)* #(#others)* _ => false }
        }
        #other_name
        fn when_absent(strict: bool) -> Option<Self> { #absent }
        fn describe(shapes: &mut #root::Shapes) -> #root::Shape {
            shapes.named(::core::any::type_name::<Self>(), #title, #about, |shapes| {
                #roles
                #about_text
                #(#ways)*
                #root::TypeKind::Struct { list: #list, fields: #fields }
            })
        }
    })
}

fn of_enum(root: &TokenStream, title: &str, about: &str, data: &syn::DataEnum, whole: bool) -> Result<TokenStream> {
    let mut parts = [const { Vec::<TokenStream>::new() }; 8];
    let [each, kinds, names, sets, reads, shapes, numbers, copies] = &mut parts;
    let (mut keys, mut old_names) = (Vec::new(), Vec::new());
    // Variants share them: a field of the same name means the same.
    let mut roles = [Vec::new(), Vec::new()];
    let mut first_choice = None;
    for (i, variant) in data.variants.iter().enumerate() {
        let options = options(&variant.attrs, &["was"])?;
        let shape = Shape::new(&variant.fields, false)?;
        if shape.fields.iter().any(|f| f.options.added) {
            return Err(Error::new_spanned(variant, "only a field of a struct can be `added`"));
        }
        if shape.also().next().is_some() {
            return Err(Error::new_spanned(variant, "only a field of a struct can have an `also`"));
        }
        roles.iter_mut().zip(shape.roles()).for_each(|(all, own)| all.extend(own));
        let (name, key, about) = (&variant.ident, snake(&variant.ident.to_string()), doc(&variant.attrs));
        let (braces, number) = (shape.braces(), i as u64);
        old_names.extend(options.was.iter().map(|was| quote!((#was, #key))));
        let unit = variant.fields.is_empty();
        if variant.attrs.iter().any(|a| a.path().is_ident("default")) {
            first_choice = Some(quote!(Self::#name {}));
        }
        numbers.push(quote!(Self::#name { .. } => #number,));
        kinds.push(quote!(Self::#name { .. } => #unit,));
        names.push(quote!(Self::#name { .. } => #key,));
        if !unit {
            let item = if shape.bare {
                let held = &shape.fields[0].held;
                quote!(#held)
            } else {
                let group = shape.group(root);
                quote!(&#group)
            };
            each.push(quote!(Self::#name #braces => visit(#root::Part { key: #key, item: #item, saved: true }),));
            let set = shape.set(root, &format!("{title}::{name}"));
            sets.push(quote!(Self::#name #braces if key == #key => {
                reader.within(#key, |reader| { #set });
                return;
            }));
        }
        let copy = shape.copy(root, &quote!(Self::#name));
        copies.push(quote!(Self::#name #braces => #copy,));
        let read = shape.read(root, &format!("{title}::{name}"), &quote!(Self::#name));
        let read = if unit { quote!(reader.nothing(value).then_some(Self::#name {})) } else { read };
        reads.push(quote! {
            if key == #key {
                return reader.within(#key, |reader| #read);
            }
        });
        let (fields, bare, list) = (shape.shape(root), shape.bare, shape.list);
        shapes.push(quote!(#root::VariantShape { name: #key, doc: #about, bare: #bare, list: #list, fields: #fields }));
        keys.push(key);
    }
    let absent = match (whole, first_choice) {
        (true, _) => quote!(Some(<Self as ::core::default::Default>::default())),
        (false, Some(choice)) => quote!(Some(#choice)),
        (false, None) => quote!(None),
    };
    let roles = say_roles(roles);
    Ok(quote! {
        fn part_kind(&self) -> #root::Kind {
            let unit = match self { #(#kinds)* };
            if unit { #root::Kind::Leaf } else { #root::Kind::Object }
        }
        fn to_value(&self) -> #root::Value {
            let unit = match self { #(#kinds)* };
            if unit { return #root::Value::from(match self { #(#names)* }); }
            #root::whole(self, false)
        }
        fn to_save(&self) -> #root::Value {
            let unit = match self { #(#kinds)* };
            if unit { return #root::Value::from(match self { #(#names)* }); }
            #root::whole(self, true)
        }
        fn variants(&self) -> &'static [&'static str] { Self::variant_names() }
        fn variant_names() -> &'static [&'static str] { &[#(#keys),*] }
        fn hash_state(&self, hash: &mut #root::StateHash) {
            hash.word(match self { #(#numbers)* });
            self.each_part(&mut |part| part.item.hash_state(hash));
        }
        fn each_part(&self, visit: &mut dyn FnMut(#root::Part<'_>)) {
            match self { #(#each)* #[allow(unreachable_patterns)] _ => {} }
        }
        fn set_at(&mut self, path: &[&str], value: &#root::Value, reader: &mut #root::Reader) {
            let named = path.is_empty() && value.is_string();
            let found = reader.choice(#title, &[#(#keys),*], &[#(#old_names),*], path, value);
            let Some((key, path, value)) = found else { return };
            let now = match self { #(#names)* };
            // It is that one already, and nothing is said about its fields.
            if named && key == now { return; }
            match self { #(#sets)* #[allow(unreachable_patterns)] _ => {} }
            if !path.is_empty() {
                return reader.problem(format!("it is `{now}` now, not `{key}`"), format!("set the whole `{key}` first"));
            }
            let whole = #root::Value::Object([(key.to_owned(), value.clone())].into_iter().collect());
            if let Some(new) = Self::from_value(&whole, reader) { *self = new; }
        }
        fn from_value(value: &#root::Value, reader: &mut #root::Reader) -> Option<Self> {
            let (key, _, value) = reader.choice(#title, &[#(#keys),*], &[#(#old_names),*], &[], value)?;
            #(#reads)*
            reader.no_variant(#title, key, &[#(#keys),*]);
            None
        }
        fn copy_state(&self, reader: &mut #root::Reader) -> Option<Self> {
            match self { #(#copies)* #[allow(unreachable_patterns)] _ => None }
        }
        fn when_absent(strict: bool) -> Option<Self> { #absent }
        fn describe(shapes: &mut #root::Shapes) -> #root::Shape {
            shapes.named(::core::any::type_name::<Self>(), #title, #about, |shapes| {
                #roles
                #root::TypeKind::Enum { variants: vec![#(#shapes),*] }
            })
        }
    })
}

fn name_component(input: &DeriveInput) -> Result<TokenStream> {
    let root = root();
    let mut key = snake(&input.ident.to_string());
    for attribute in input.attrs.iter().filter(|a| a.path().is_ident("component")) {
        attribute.parse_nested_meta(|meta| {
            if !meta.path.is_ident("name") {
                return Err(meta.error("`component` only has `name`"));
            }
            key = meta.value()?.parse::<syn::LitStr>()?.value();
            Ok(())
        })?;
    }
    let (name, about) = (&input.ident, doc(&input.attrs));
    let generics = bounded(&input.generics, &root);
    let (with, names, filter) = generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #with #root::Component for #name #names #filter {
            const NAME: &'static str = #key;
            const ABOUT: &'static str = #about;
        }
    })
}

fn expand_key(input: &DeriveInput) -> Result<TokenStream> {
    let root = root();
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(&input.ident, "only an enum without data can derive `Key`"));
    };
    let mut pairs = Vec::new();
    for variant in &data.variants {
        if !variant.fields.is_empty() {
            return Err(Error::new_spanned(variant, "a key has no data"));
        }
        pairs.push((&variant.ident, snake(&variant.ident.to_string())));
    }
    let (names, keys): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let name = &input.ident;
    Ok(quote! {
        #[automatically_derived]
        impl #root::Key for #name {
            fn text(&self) -> String { match self { #(Self::#names => #keys),* }.to_owned() }
            fn parse(text: &str) -> Option<Self> {
                let text = #root::exact(&[#(#keys),*], text)?;
                #(if text == #keys { return Some(Self::#names); })*
                None
            }
        }
    })
}
