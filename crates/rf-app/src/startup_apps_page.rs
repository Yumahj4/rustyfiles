//! Settings › General › Startup apps: a per-user view of the entries Windows exposes in StartupApproved.

use std::collections::HashSet;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::settings_view::{self, button, card};
use crate::t;
use crate::theme::Palette;
use rf_win::startup::{Approval, Source, StartupEntry};

#[derive(Default)]
struct State {
    entries: Option<Vec<StartupEntry>>,
    loading: bool,
    pending: HashSet<String>,
    error: Option<String>,
}

impl Global for State {}

fn state(cx: &mut App) -> &mut State {
    if !cx.has_global::<State>() {
        cx.set_global(State::default());
    }
    cx.global_mut::<State>()
}

fn load(cx: &mut App) {
    if state(cx).loading {
        return;
    }
    state(cx).loading = true;
    cx.spawn(async move |cx| {
        let entries = cx.background_spawn(async { rf_win::startup::list() }).await;
        cx.update(|cx| {
            let st = cx.global_mut::<State>();
            st.loading = false;
            st.entries = Some(entries.into_iter().filter(|e| listed_source(e.source)).collect());
            cx.refresh_windows();
        });
    })
    .detach();
}

fn listed_source(source: Source) -> bool {
    matches!(
        source,
        Source::RunMachine | Source::RunMachine32 | Source::RunUser | Source::StartupFolderUser | Source::StartupFolderCommon
    )
}

fn entry_id(entry: &StartupEntry) -> String {
    format!("{:?}:{}", entry.source, entry.name.to_lowercase())
}

fn change(entry: StartupEntry, enabled: bool, cx: &mut App) {
    let id = entry_id(&entry);
    if state(cx).pending.contains(&id) {
        return;
    }
    let st = state(cx);
    st.pending.insert(id.clone());
    st.error = None;
    cx.spawn(async move |cx| {
        let result = cx.background_spawn(async move { rf_win::startup::set_enabled(&entry, enabled) }).await;
        cx.update(|cx| {
            let st = cx.global_mut::<State>();
            st.pending.remove(&id);
            match result {
                Ok(()) => {
                    st.entries = None;
                    st.error = None;
                    load(cx);
                }
                Err(error) => st.error = Some(error),
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

fn source_label(source: Source) -> &'static str {
    match source {
        Source::RunMachine | Source::RunMachine32 => t!("Kayıt defteri · tüm kullanıcılar"),
        Source::RunUser => t!("Kayıt defteri · bu kullanıcı"),
        Source::StartupFolderUser => t!("Başlangıç klasörü · bu kullanıcı"),
        Source::StartupFolderCommon => t!("Başlangıç klasörü · tüm kullanıcılar"),
        _ => t!("Başlangıç girdisi"),
    }
}

fn row(entry: &StartupEntry, p: &Palette, pending: bool) -> AnyElement {
    let title = if entry.name.trim().is_empty() { entry.program.clone() } else { entry.name.clone() };
    let detail = if entry.program.trim().is_empty() {
        source_label(entry.source).to_string()
    } else {
        format!("{} · {}", source_label(entry.source), entry.program)
    };
    let control = if pending {
        div().text_sm().text_color(p.text_secondary).child(t!("Kaydediliyor…")).into_any_element()
    } else if rf_win::startup::can_change(entry) {
        let enabled = entry.enabled();
        let item = entry.clone();
        settings_view::switch(format!("startup-{}", entry_id(entry)), p, enabled, move |_, cx| change(item.clone(), !enabled, cx))
    } else {
        let status = match entry.approval {
            Approval::Unknown => t!("Durum bilinmiyor; bu giriş değiştirilmedi"),
            Approval::Disabled { .. } => t!("Devre dışı"),
            Approval::Enabled { .. } | Approval::NoRecord => t!("Etkin"),
            Approval::NotApplicable => t!("Windows tarafından yönetiliyor"),
        };
        div().text_sm().text_color(p.text_secondary).child(status).into_any_element()
    };
    card(p, L::Power, &title, Some(&detail), control)
}

pub fn page(p: &Palette, cx: &mut App) -> Vec<AnyElement> {
    if settings_view::collecting() {
        return vec![div().child(t!("Başlangıç uygulamaları")).into_any_element()];
    }
    if state(cx).entries.is_none() {
        load(cx);
    }

    let st = state(cx);
    let entries = st.entries.clone();
    let loading = st.loading;
    let pending = st.pending.clone();
    let error = st.error.clone();
    let mut out = vec![
        v_flex()
            .pb_1()
            .child(div().max_w(px(680.)).text_sm().text_color(p.text_secondary).child(t!("Etkinleştirin veya devre dışı bırakın. Bu sayfa kayıt defteri girişlerini ve Başlangıç klasöründeki kısayolları gösterir; Mağaza uygulamaları ve Zamanlanmış Görevler Windows'un başlangıç ayarlarından yönetilir.")))
            .child(
                h_flex()
                    .gap_2()
                    .child(button("startup-apps-refresh", p, t!("Yeniden yükle"), |_, cx| {
                        state(cx).entries = None;
                        state(cx).error = None;
                        load(cx);
                    }))
                    .child(button("startup-apps-windows", p, t!("Windows başlangıç ayarlarını aç"), |_, _| {
                        crate::dock::panel_parts::open_uri("ms-settings:startupapps");
                    })),
            )
            .into_any_element(),
    ];
    if let Some(error) = error {
        out.push(card(p, L::CircleAlert, t!("Değişiklik kaydedilemedi"), Some(&error), div().into_any_element()));
    }
    if loading && entries.is_none() {
        out.push(card(p, L::LoaderCircle, t!("Başlangıç girdileri yükleniyor…"), None, div().into_any_element()));
        return out;
    }
    let Some(entries) = entries else { return out };
    if entries.is_empty() {
        out.push(card(p, L::Power, t!("Başlangıç uygulaması bulunamadı"), Some(t!("Windows'un ek başlangıç girdileri için Windows başlangıç ayarlarını açın.")), div().into_any_element()));
    } else {
        out.extend(entries.iter().map(|entry| row(entry, p, pending.contains(&entry_id(entry)))));
    }
    out
}
