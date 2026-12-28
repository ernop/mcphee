pub mod api;
pub mod bigrams;
pub mod caps;
pub mod checker;
#[cfg(feature = "harper")]
pub mod harper;
pub mod hunspell;
pub mod origins;
pub mod repetition;
pub mod space_cleaner;
pub mod spec;
pub mod style;
pub mod text;
pub mod thesaurus;
pub mod utf16;
pub mod viterbi;

pub use api::{
    dispatch_json, dispatch_read_req, dispatch_stateless_json, dispatch_write_req, is_mutating_cmd,
    load_text_asset, parse_request, DispatchReq,
};
#[cfg(feature = "android-api")]
pub use checker::{
    AndroidAnalysis, AndroidBackwardFix, AndroidFix, AndroidImeCheck, AndroidIssue,
    AndroidIssueCounts, AndroidLocalFixPlan,
};
pub use checker::{
    AnalyzeOpts, CheckerCatalogItem, CheckerOverride, LocalFixResult, McPheeEngine, PlannedEdit,
    SnippetEntry, SpanFix, WebIssueDto,
};
pub use hunspell::HunspellDict;
pub use spec::McPheeSpec;
pub use style::{PersonalFormIndex, PersonalStyleBundle, StyleValidationResult};
