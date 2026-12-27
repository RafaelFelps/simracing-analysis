use dioxus::prelude::*;
use icons::X;

#[component]
pub fn Dialog(#[props(into)] title: String, on_close: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6 animate-in fade-in-0",
            onclick: move |_| on_close.call(()),
            div {
                role: "dialog",
                aria_modal: "true",
                aria_label: "{title}",
                tabindex: "-1",
                class: "flex max-h-full w-full max-w-2xl flex-col gap-4 rounded-xl border bg-card p-6 shadow-lg outline-none animate-in zoom-in-95",
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                onkeydown: move |e| if e.key() == Key::Escape { on_close.call(()) },
                onclick: move |e| e.stop_propagation(),
                div { class: "flex items-center justify-between",
                    h2 { class: "text-lg font-semibold", "{title}" }
                    button {
                        r#type: "button",
                        aria_label: "Fechar",
                        class: "rounded-sm text-muted-foreground transition-colors hover:text-foreground",
                        onclick: move |_| on_close.call(()),
                        X { class: "size-4" }
                    }
                }
                {children}
            }
        }
    }
}
