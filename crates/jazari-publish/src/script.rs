//! ActionScript through `jazari-as2`: frame scripts, instance handlers,
//! linkage class registration, AS2 class modules and the stage hook.
//!
//! A script that fails to compile is skipped: its diagnostics (errors,
//! located by the origin passed in) are added and the publish continues.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use jazari_as2::{ButtonHandler, ClipHandler, Origin, SceneContext};
use swf::{ClipEventFlag, ExportedAsset, Tag};

use crate::context::{CharKind, Ctx};
use crate::display::push;
use crate::tags::{self, RawTag};

/// `stop();` as a DoAction payload.
pub const STOP: [u8; 2] = [0x07, 0x00];

/// The scene context for scripts of scene `scene`: the document's scene
/// table (every scene's name and first root frame, in order; scenes are
/// concatenated, see `movie.rs`).
pub fn scene_context(ctx: &Ctx<'_>, scene: usize) -> SceneContext {
    SceneContext {
        scenes: ctx.scenes.clone(),
        current: scene,
    }
}

/// Compiles a frame script; `scene` is the scene index for a scene timeline
/// (scene gotos then resolve at compile time). `None` when it has no code
/// or fails (reported).
pub fn frame_actions(
    ctx: &mut Ctx<'_>,
    src: &str,
    origin: &Origin,
    scene: Option<usize>,
) -> Option<Vec<u8>> {
    let scenes = scene.map(|s| scene_context(ctx, s));
    match ctx.as2.compile_frame_in(src, origin, scenes.as_ref()) {
        Ok(bytes) if bytes.is_empty() => None,
        Ok(bytes) => Some(bytes),
        Err(diags) => {
            ctx.extend(diags);
            None
        }
    }
}

/// Compiles the `onClipEvent`/`on` handlers of a movie clip instance.
/// `None` when there are none or the instance fails (reported).
pub fn clip_handlers(
    ctx: &mut Ctx<'_>,
    src: &str,
    origin: &Origin,
) -> Option<Rc<Vec<ClipHandler>>> {
    match ctx.as2.compile_clip_handlers(src, origin) {
        Ok(handlers) => {
            let mut ok = Vec::with_capacity(handlers.len());
            for h in handlers {
                let key_press = h.events.contains(ClipEventFlag::KEY_PRESS);
                if key_press && h.key_code.is_none() {
                    ctx.error(
                        origin.clone(),
                        "an on(keyPress) handler has no key code; it is left out",
                    );
                    continue;
                }
                ok.push(h);
            }
            (!ok.is_empty()).then(|| Rc::new(ok))
        }
        Err(diags) => {
            ctx.extend(diags);
            None
        }
    }
}

/// Compiles the `on` handlers of a button instance; `scene` is the scene
/// index when the button sits on a scene timeline. `None` when the instance
/// fails (reported).
pub fn button_handlers(
    ctx: &mut Ctx<'_>,
    src: &str,
    scene: Option<usize>,
    origin: &Origin,
) -> Option<Vec<ButtonHandler>> {
    let scenes = scene.map(|s| scene_context(ctx, s));
    match ctx
        .as2
        .compile_button_handlers_in(src, origin, scenes.as_ref())
    {
        Ok(handlers) => Some(handlers),
        Err(diags) => {
            ctx.extend(diags);
            None
        }
    }
}

/// `Object.registerClass("<identifier>", <class>);` for a linked symbol.
pub fn register_class(
    ctx: &mut Ctx<'_>,
    identifier: &str,
    class: &str,
    origin: &Origin,
) -> Option<Vec<u8>> {
    let ok_class = !class.is_empty()
        && class.split('.').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        });
    if !ok_class {
        ctx.error(
            origin.clone(),
            format!("'{class}' is not a valid AS2 class name"),
        );
        return None;
    }
    let id = identifier.replace('\\', "\\\\").replace('"', "\\\"");
    let src = format!("Object.registerClass(\"{id}\", {class});\n");
    frame_actions(ctx, &src, origin, None)
}

/// Locates a class compile error in the file of a linkage class at the
/// symbol that names that class, and says so in the message.
fn attribute_to_symbol(
    mut d: jazari_as2::Diagnostic,
    linked: &[(String, String)],
) -> jazari_as2::Diagnostic {
    let Some(file) = d.origin.file.as_deref() else {
        return d;
    };
    let file = file.replace('\\', "/");
    let owner = linked.iter().find(|(class, _)| {
        let path = format!("{}.as", class.replace('.', "/"));
        file == path || file.ends_with(&format!("/{path}"))
    });
    if let Some((class, symbol)) = owner {
        if d.origin.timeline.is_none() {
            d.origin.timeline = Some(symbol.clone());
        }
        d.message = format!("linkage class '{class}': {}", d.message);
    }
    d
}

/// The classes of `names` that compile, once compiling them together has
/// failed: every class they need is checked on its own, once
/// ([`Compiler::check_class`](jazari_as2::Compiler::check_class)), a class
/// is kept when it compiles and every class it needs is kept, and the
/// names kept are compiled together into their modules, in the order they
/// must run. The errors are those of the classes that failed. Should the
/// classes kept still fail together, each is compiled on its own (with the
/// classes it needs) and the modules are kept once each, in order.
///
/// Flash 8 does the same (Flash 8 oracle, 2026-11-10; a syntax error and an
/// unknown type): with one class of several failing, it reports that class,
/// leaves it out with the classes that need it (a subclass, a class that
/// calls it) and publishes the others; the frame scripts still run, the
/// missing class reading as undefined. Two classes with a static `main`,
/// which only Rascal's joint compile rejects (MTASC's entry point), are
/// both published without a word, as Flash 8 publishes them. A translated
/// document's runtime class (`jazari.as3.Runtime`) is kept when a user
/// class fails.
fn compile_each(
    as2: &jazari_as2::Compiler,
    names: &[String],
) -> (Vec<jazari_as2::ClassModule>, Vec<jazari_as2::Diagnostic>) {
    let mut checks: BTreeMap<String, jazari_as2::ClassCheck> = BTreeMap::new();
    let mut pending = names.to_vec();
    while let Some(name) = pending.pop() {
        if checks.contains_key(&name) {
            continue;
        }
        let check = as2.check_class(&name);
        pending.extend(check.needs.iter().cloned());
        checks.insert(name, check);
    }
    let mut kept: BTreeSet<&str> = checks
        .iter()
        .filter(|(_, c)| c.errors.is_empty())
        .map(|(n, _)| n.as_str())
        .collect();
    loop {
        let lost: Vec<&str> = kept
            .iter()
            .copied()
            .filter(|n| checks[*n].needs.iter().any(|d| !kept.contains(d.as_str())))
            .collect();
        if lost.is_empty() {
            break;
        }
        for n in lost {
            kept.remove(n);
        }
    }
    let mut errors: Vec<_> = checks.values().flat_map(|c| c.errors.clone()).collect();
    let roots: Vec<String> = names
        .iter()
        .filter(|n| kept.contains(n.as_str()))
        .cloned()
        .collect();
    if let Ok(modules) = as2.compile_classes(&roots) {
        return (modules, errors);
    }
    let mut modules: Vec<jazari_as2::ClassModule> = Vec::new();
    for name in &roots {
        match as2.compile_classes(std::slice::from_ref(name)) {
            Ok(found) => {
                for m in found {
                    if !modules.iter().any(|k| k.name == m.name) {
                        modules.push(m);
                    }
                }
            }
            Err(diags) => errors.extend(diags),
        }
    }
    (modules, errors)
}

/// The stage build's frame 1 script (`stop()` plus the `jz_goto` callback).
pub fn stage_hook(ctx: &mut Ctx<'_>) -> Option<Vec<u8>> {
    match jazari_as2::stage_goto_hook() {
        Ok(bytes) => Some(bytes),
        Err(diags) => {
            ctx.extend(diags);
            None
        }
    }
}

/// Compiles the AS2 classes the scripts referenced plus `linked` (linkage
/// classes, each with the symbol that names it) into `__Packages` modules:
/// for each, an empty DefineSprite, its ExportAssets and its DoInitAction,
/// in the order the modules must run. A class that fails to compile is
/// reported and left out, with the classes that need it; the others are
/// published, as Flash 8 does ([`compile_each`]). An error in a linkage
/// class's file is located at the symbol that names it.
pub fn class_tags(ctx: &mut Ctx<'_>, linked: &[(String, String)]) -> Vec<RawTag> {
    let mut names = ctx.as2.referenced_classes();
    names.extend(linked.iter().map(|(class, _)| class.clone()));
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Vec::new();
    }
    let modules = match ctx.as2.compile_classes(&names) {
        Ok(m) => m,
        Err(_) => {
            let (modules, diags) = compile_each(ctx.as2, &names);
            let diags: Vec<_> = diags
                .into_iter()
                .map(|d| attribute_to_symbol(d, linked))
                .collect();
            ctx.extend(diags);
            modules
        }
    };
    let mut out = Vec::new();
    for m in modules {
        let origin = Origin {
            file: Some(format!("class {}", m.name)),
            ..Origin::default()
        };
        let Some(id) = ctx.reserve_id(&origin) else {
            break;
        };
        let mut defs = vec![tags::sprite(id, 0, &[])];
        let export = format!("__Packages.{}", m.name);
        push(
            ctx,
            &mut defs,
            &origin,
            &Tag::ExportAssets(vec![ExportedAsset {
                id,
                name: export.as_str().into(),
            }]),
        );
        push(
            ctx,
            &mut defs,
            &origin,
            &Tag::DoInitAction {
                id,
                action_data: &m.actions,
            },
        );
        ctx.set_definition(id, CharKind::Sprite, defs, Vec::new());
        ctx.emit_definition(id, &mut out);
    }
    out
}
