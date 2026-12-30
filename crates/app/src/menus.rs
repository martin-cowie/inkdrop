//! The macOS menu bar and the About window.

use gpui_kit::*;

use crate::about;

actions!(inkdrop, [Quit, About]);

/// Installs the menu bar, the key bindings and the handlers for [`Quit`] and
/// [`About`].
pub fn install(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &About, cx| about::show(cx));
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([Menu {
        name: "Inkdrop".into(),
        items: vec![
            MenuItem::action("About Inkdrop", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit Inkdrop", Quit),
        ],
        disabled: false,
    }]);
}
