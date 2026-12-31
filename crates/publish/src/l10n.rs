use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};

thread_local! {
    static CATALOGUE: FluentBundle<FluentResource> = {
        let mut bundle = FluentBundle::new(vec!["en-US".parse().unwrap()]);
        bundle.set_use_isolating(false);
        let source = include_str!("../locales/en-US/publish.ftl");
        bundle.add_resource(FluentResource::try_new(source.to_owned()).unwrap()).unwrap();
        bundle
    };
}

pub(crate) fn conflict_suffix(time: &str) -> String {
    CATALOGUE.with(|bundle| {
        let pattern = bundle
            .get_message("publish-conflict-suffix")
            .unwrap()
            .value()
            .unwrap();
        let mut args = FluentArgs::new();
        args.set("time", time);
        let mut errors = Vec::new();
        let suffix = bundle.format_pattern(pattern, Some(&args), &mut errors);
        debug_assert!(errors.is_empty(), "{errors:?}");
        suffix.into_owned()
    })
}
