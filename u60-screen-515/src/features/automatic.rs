use super::{Data, Page, registry::PAGES};
use screen_engine::registry::Submission;

pub fn action(id: &str) -> Option<&'static str> {
    match PAGES.get(id)?.spec.submission {
        Submission::Explicit => None,
        Submission::OnEdit(action, _) => Some(action),
    }
}

pub fn interruption(id: &str, page: &Page, _readings: &Data) -> bool {
    let Some(Submission::OnEdit(_, interrupt)) = PAGES.get(id).map(|p| p.spec.submission) else {
        return false;
    };
    page.fields
        .iter()
        .any(|field| field.dirty() && interrupt.requires_confirmation(&field.key, &field.value))
}
