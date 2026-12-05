//! UI strings are shipped in the executable and resolve against the active locale.
use fluent::{FluentBundle, FluentResource};
use std::cell::Cell;

thread_local! {
    static CHINESE: Cell<bool> = const { Cell::new(false) };
    static EN: FluentBundle<FluentResource> = bundle("en-US", include_str!("../csgo_gc/editor/languages/en-US.ftl"));
    static ZH: FluentBundle<FluentResource> = bundle("zh-Hans", include_str!("../csgo_gc/editor/languages/zh-Hans.ftl"));
}

fn bundle(language: &str, source: &str) -> FluentBundle<FluentResource> {
    let mut bundle = FluentBundle::new(vec![language.parse().expect("valid locale identifier")]);
    let resource = FluentResource::try_new(source.to_owned()).expect("valid bundled translations");
    bundle.add_resource(resource).expect("unique message IDs");
    bundle
}

pub fn set_language(language: &str) {
    CHINESE.set(language == "zh-Hans");
}

pub fn translate(key: &str) -> String {
    fn lookup(bundle: &FluentBundle<FluentResource>, key: &str) -> Option<String> {
        let value = bundle.get_message(key)?.value()?;
        Some(
            bundle
                .format_pattern(value, None, &mut Vec::new())
                .into_owned(),
        )
    }

    if CHINESE.get()
        && let Some(value) = ZH.with(|bundle| lookup(bundle, key))
    {
        return value;
    }
    EN.with(|bundle| lookup(bundle, key))
        .unwrap_or_else(|| key.to_owned())
}

#[macro_export]
macro_rules! tr {
    ($key:expr) => {
        $crate::i18n::translate($key)
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_locales_are_valid() {
        super::set_language("en-US");
        assert_eq!(tr!("sidebar-inventory"), "Inventory");
        super::set_language("zh-Hans");
        assert_eq!(tr!("sidebar-inventory"), "库存");
    }
}
