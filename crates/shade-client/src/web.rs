//! The page around the canvas (`web/index.html`).

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        console_error_panic_hook::hook(info);
        show_error(&info.to_string());
    }));
    super::run();
}

/// A parameter of the page's address.
pub fn query(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)
}

fn body() -> Option<web_sys::HtmlElement> {
    web_sys::window()?.document()?.body()
}

/// Puts the room into the page's address, so the link leads to the same room.
pub fn remember(seed: u32, room: u32) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let search = window.location().search().unwrap_or_default();
    let (Ok(parameters), Ok(history)) = (
        web_sys::UrlSearchParams::new_with_str(&search),
        window.history(),
    ) else {
        return;
    };
    parameters.set("seed", &seed.to_string());
    parameters.set("room", &room.to_string());
    let address = format!("?{}", String::from(parameters.to_string()));
    let null = wasm_bindgen::JsValue::NULL;
    let _ = history.replace_state_with_url(&null, "", Some(&address));
}

/// Asks for a seed with the browser's prompt.
pub fn ask_seed(now: u32) -> Option<u32> {
    let window = web_sys::window()?;
    let answer = window
        .prompt_with_message_and_default("The rooms' seed (a number):", &now.to_string())
        .ok()??;
    answer.trim().parse().ok()
}

/// The first frame is on its way: the page takes its loading note away.
pub fn ready() {
    if let Some(body) = body() {
        let _ = body.set_attribute("data-ready", "");
    }
}

/// Shows `message` instead of the game.
pub fn show_error(message: &str) {
    let note = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("note"));
    if let (Some(body), Some(note)) = (body(), note) {
        let _ = body.set_attribute("data-failed", "");
        note.set_text_content(Some(&format!("Shade could not run: {message}")));
    }
}

/// Puts the game's state on the page (`window.shade`, JSON) for its checks.
pub fn publish(state: &str) {
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::set(&window, &"shade".into(), &state.into());
    }
}
