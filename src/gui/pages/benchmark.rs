//! The Overview page: the network in use, the benchmark setup, the recommendation and the
//! measured results, in the order a person needs them.

use std::net::IpAddr;

use eframe::egui::{self, Align, Layout, Sense, Vec2};

use crate::bench::{Row, SecurityStatus};
use crate::gui::actions::{RunScope, UiAction};
use crate::gui::components::{self, ButtonKind, Tone};
use crate::gui::icons::{self, Icon};
use crate::gui::state::{AppState, LayoutMode, ViewContext};
use crate::gui::theme::{self, Tokens};
use crate::i18n;
use crate::profile::Profile;
use crate::recommend::Recommendation;

const CARD_GAP: f32 = 12.0;
const PAGE_MAX_WIDTH: f32 = 1180.0;

/// Draw the desktop Overview. The same renderer will also feed the tablet/mobile layout once the
/// mobile shell is in place.
pub fn render_overview(
    state: &mut AppState,
    cx: &ViewContext,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
) {
    let tokens = theme::tokens(state.settings.theme, ui.ctx().theme());
    let touch = cx.layout == LayoutMode::Mobile;
    ui.set_max_width(ui.available_width().min(PAGE_MAX_WIDTH));

    // A side column narrower than ~300 pt makes the recommendation pills and metric tiles
    // cramped, especially after system-bar insets in landscape.
    let two_columns = ui.available_width() >= 820.0;
    if two_columns {
        i18n::horizontal_top(ui, |ui| {
            let gap = 16.0;
            let main_width = ((ui.available_width() - gap) * 0.62).max(420.0);
            ui.allocate_ui_with_layout(
                Vec2::new(main_width, ui.available_height()),
                Layout::top_down(i18n::align()),
                |ui| {
                    current_dns_card(state, cx, ui, actions, tokens, touch);
                    ui.add_space(CARD_GAP);
                    profile_card(state, ui, actions, tokens, touch);
                    ui.add_space(CARD_GAP);
                    results_card(state, ui, actions, tokens, touch);
                },
            );
            ui.add_space(gap);
            let side_width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(side_width, ui.available_height()),
                Layout::top_down(i18n::align()),
                |ui| {
                    recommendation_card(state, cx, ui, actions, tokens, touch);
                    ui.add_space(CARD_GAP);
                    progress_card(state, cx, ui, actions, tokens, touch);
                },
            );
        });
    } else {
        current_dns_card(state, cx, ui, actions, tokens, touch);
        ui.add_space(CARD_GAP);
        recommendation_card(state, cx, ui, actions, tokens, touch);
        ui.add_space(CARD_GAP);
        profile_card(state, ui, actions, tokens, touch);
        ui.add_space(CARD_GAP);
        progress_card(state, cx, ui, actions, tokens, touch);
        ui.add_space(CARD_GAP);
        results_card(state, ui, actions, tokens, touch);
    }
}

fn card_heading(ui: &mut egui::Ui, icon: Icon, title: &str, tokens: Tokens) {
    i18n::horizontal(ui, |ui| {
        icons::paint_in(ui, icon, 18.0, tokens.accent, Sense::hover());
        ui.label(crate::i18n::rich(title).size(16.0).strong());
    });
}

fn current_dns_card(
    state: &AppState,
    cx: &ViewContext,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    touch: bool,
) {
    components::card(ui, |ui| {
        ui.set_width(ui.available_width());
        i18n::horizontal(ui, |ui| {
            card_heading(ui, Icon::Server, "Current DNS", tokens);
            ui.with_layout(i18n::trailing_layout(Align::Center), |ui| {
                if components::button(
                    ui,
                    "Refresh detection",
                    ButtonKind::Ghost,
                    touch,
                    cx.capabilities.can_detect_system_dns && !state.running,
                )
                .clicked()
                {
                    actions.push(UiAction::RefreshDetection);
                }
            });
        });
        ui.add_space(8.0);

        let current = state.current_dns();
        if current.is_empty() {
            ui.label(
                crate::i18n::rich("Not detected yet")
                    .size(15.0)
                    .color(tokens.muted),
            );
            ui.label(
                crate::i18n::rich("Refresh detection to compare a future run with this network.")
                    .size(12.0)
                    .color(tokens.muted),
            );
        } else {
            ui.label(
                crate::i18n::rich(join_addresses(&current))
                    .monospace()
                    .size(19.0)
                    .strong(),
            );
            if let Some(system) = &state.system {
                let mut details = Vec::new();
                if let Some(interface) = &system.interface {
                    details.push(i18n::fill_raw("on {}", &[interface]));
                }
                if let Some(source) = &system.source {
                    details.push(i18n::fill_raw("via {}", &[source]));
                }
                if let Some(matched) = state.recommendation().current {
                    details.push(i18n::fill_raw("matched {}", &[&matched.label]));
                }
                if !details.is_empty() {
                    ui.label(
                        crate::i18n::rich_visual(details.join(" · "))
                            .size(12.0)
                            .color(tokens.muted),
                    );
                }
            }
        }
    });
}

fn profile_card(
    state: &AppState,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    touch: bool,
) {
    components::card(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading(ui, Icon::Gauge, "Benchmark setup", tokens);
        ui.add_space(8.0);
        ui.label(crate::i18n::rich("Profile").size(12.0).color(tokens.muted));

        // A profile change during a run would desync the report from the settings that
        // produced it; disable the whole control until the run finishes.
        ui.add_enabled_ui(!state.running, |ui| {
            let mut profile = state.settings.profile;
            let options = Profile::ALL.map(|profile| (profile, profile.label()));
            if components::segmented(ui, "overview-profile", &mut profile, &options, touch) {
                actions.push(UiAction::SetProfile(profile));
            }
            ui.label(
                crate::i18n::rich(profile.description())
                    .size(13.0)
                    .color(tokens.muted),
            );
        });

        let values = state.settings.profile.values();
        let detail = match values {
            Some(values) => i18n::fill(
                "{} ms timeout · {} jobs · {} repeat · {} cached rounds · {} random lookups",
                &[
                    &values.timeout_ms,
                    &values.jobs,
                    &values.repeat,
                    &values.cached_rounds,
                    &values.random_lookups,
                ],
            ),
            None => {
                let depth = state.settings.depth();
                i18n::fill(
                    "{} ms timeout · {} jobs · {} repeat · {} cached rounds · {} random lookups",
                    &[
                        &state.settings.timeout_ms,
                        &state.settings.jobs,
                        &state.settings.repeat,
                        &depth.cached_rounds,
                        &depth.random_lookups,
                    ],
                )
            }
        };
        ui.label(
            crate::i18n::rich(detail)
                .monospace()
                .size(11.5)
                .color(tokens.muted),
        );

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        let selected = state.selected_in_catalog();
        let visible = state.visible_catalog().len();
        i18n::horizontal_wrapped(ui, |ui| {
            if components::button(
                ui,
                "Test selected",
                ButtonKind::Secondary,
                touch,
                !state.running && selected > 0,
            )
            .clicked()
            {
                actions.push(UiAction::Run(RunScope::Selected));
            }
            if components::button(
                ui,
                "Test all",
                ButtonKind::Secondary,
                touch,
                !state.running && visible > 0,
            )
            .clicked()
            {
                actions.push(UiAction::Run(RunScope::All));
            }
        });
        // Keep the counts on their own line: beside two touch-sized buttons they wrap
        // mid-phrase on a 360 dp phone.
        let counts = i18n::fill("{} selected · {} available", &[&selected, &visible]);
        ui.label(crate::i18n::rich(counts).size(12.0).color(tokens.muted));
        ui.add_space(4.0);
        i18n::horizontal_wrapped(ui, |ui| {
            let favorites = state.favourites_in_catalog();
            if components::button(
                ui,
                "Test favourites",
                ButtonKind::Ghost,
                touch,
                !state.running && favorites > 0,
            )
            .clicked()
            {
                actions.push(UiAction::Run(RunScope::Favorites));
            }
            if components::button(
                ui,
                "Test current",
                ButtonKind::Ghost,
                touch,
                !state.running && !state.current_dns().is_empty(),
            )
            .clicked()
            {
                actions.push(UiAction::Run(RunScope::CurrentDns));
            }
        });
        if state.favourites_in_catalog() == 0 {
            ui.label(
                crate::i18n::rich(if state.settings.favorites.is_empty() {
                    "Star at least one resolver in Servers to enable Test favourites."
                } else {
                    "No favourite is available for the current protocol."
                })
                .size(11.5)
                .color(tokens.muted),
            );
        }
    });
}

fn recommendation_card(
    state: &AppState,
    cx: &ViewContext,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    touch: bool,
) {
    components::card(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading(ui, Icon::Check, "Recommendation", tokens);
        ui.add_space(8.0);

        let recommendation = state.recommendation();
        let Some(overall) = recommendation.overall.clone() else {
            ui.label(
                crate::i18n::rich("No recommendation yet")
                    .size(15.0)
                    .color(tokens.muted),
            );
            ui.label(
                crate::i18n::rich("Run a benchmark and the best resolver will be explained here.")
                    .size(12.0)
                    .color(tokens.muted),
            );
            return;
        };

        // A long provider name next to the latency block used to widen the card past the
        // phone viewport, which then pushed the whole shell (and the bottom navigation) out
        // of bounds. Stack the two blocks when the card is narrow.
        if ui.available_width() < 360.0 {
            ui.label(crate::i18n::rich(&overall.label).size(22.0).strong());
            ui.label(
                crate::i18n::rich(&overall.endpoint)
                    .monospace()
                    .size(12.0)
                    .color(tokens.muted),
            );
            ui.add_space(4.0);
            i18n::horizontal(ui, |ui| {
                ui.label(crate::i18n::rich("Latency").size(11.0).color(tokens.muted));
                ui.label(
                    crate::i18n::rich(format!("{:.1} ms", overall.score))
                        .monospace()
                        .size(22.0)
                        .strong()
                        .color(tokens.accent),
                );
            });
        } else {
            i18n::horizontal(ui, |ui| {
                i18n::vertical(ui, |ui| {
                    // Reserve room for the latency column. Without this the name block takes the
                    // whole row and "Latency" / "26.7 ms" split one character per line.
                    ui.set_max_width((ui.available_width() - 112.0).max(120.0));
                    ui.label(crate::i18n::rich(&overall.label).size(22.0).strong());
                    ui.label(
                        crate::i18n::rich(&overall.endpoint)
                            .monospace()
                            .size(12.0)
                            .color(tokens.muted),
                    );
                });
                ui.with_layout(i18n::trailing_layout(Align::Center), |ui| {
                    i18n::vertical(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                crate::i18n::rich("Latency").size(11.0).color(tokens.muted),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                        ui.add(
                            egui::Label::new(
                                crate::i18n::rich(format!("{:.1} ms", overall.score))
                                    .monospace()
                                    .size(26.0)
                                    .strong()
                                    .color(tokens.accent),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
                });
            });
        }

        if !overall.description.is_empty() {
            ui.label(
                crate::i18n::rich(&overall.description)
                    .size(12.0)
                    .color(tokens.muted),
            );
        }

        if !recommendation.reasons.is_empty() {
            ui.add_space(6.0);
            // Wrap whole pills; a fixed pair per row overflows a narrow phone card.
            i18n::horizontal_wrapped(ui, |ui| {
                for reason in &recommendation.reasons {
                    components::pill(ui, reason.label(), Tone::Accent);
                }
            });
        }

        if let Some(delta) = delta_text(&recommendation) {
            let faster = recommendation.delta_ms.is_some_and(|value| value >= 0.0);
            ui.label(crate::i18n::rich(delta).size(12.0).color(if faster {
                tokens.success
            } else {
                tokens.warning
            }));
        }
        if let Some(gap) = recommendation.close_call_ms {
            ui.label(
                crate::i18n::rich(i18n::fill(
                    "The top two are within {} ms; either is a good choice.",
                    &[&format!("{gap:.1}")],
                ))
                .size(12.0)
                .color(tokens.warning),
            );
        }

        if cx.capabilities.can_apply_dns {
            ui.add_space(6.0);
            let chosen_encrypted = recommendation
                .chosen
                .as_ref()
                .is_some_and(|row| !row.is_plain());
            if chosen_encrypted {
                ui.label(
                    crate::i18n::rich(
                        "You selected an encrypted resolver. This system can only apply a plain \
                         resolver, so choose one from the results first.",
                    )
                    .size(12.0)
                    .color(tokens.warning),
                );
                let _ =
                    components::button(ui, "Use this resolver", ButtonKind::Primary, touch, false);
            } else if let Some(target) = recommendation.best_plain.clone() {
                if target.id != overall.id {
                    ui.label(
                        crate::i18n::rich(i18n::fill(
                            "Fastest applicable resolver: {} ({})",
                            &[&target.label, &target.endpoint],
                        ))
                        .size(12.0)
                        .color(tokens.muted),
                    );
                }
                if components::button(
                    ui,
                    "Use this resolver",
                    ButtonKind::Primary,
                    touch,
                    !state.running,
                )
                .clicked()
                {
                    actions.push(UiAction::Apply(target.id));
                }
            } else {
                ui.label(
                    crate::i18n::rich(
                        "No plain resolver was measured, so this system has nothing to apply from \
                         this run.",
                    )
                    .size(12.0)
                    .color(tokens.warning),
                );
            }
        } else if cx.capabilities.is_android() {
            ui.add_space(6.0);
            if components::button(
                ui,
                "Set up this resolver",
                ButtonKind::Primary,
                touch,
                !state.running,
            )
            .clicked()
            {
                actions.push(UiAction::OpenGuide(overall.id.clone()));
            }
        }

        if let Some(encrypted) = recommendation
            .best_encrypted
            .clone()
            .filter(|row| row.id != overall.id)
        {
            ui.separator();
            ui.label(
                crate::i18n::rich("Best encrypted")
                    .size(11.0)
                    .color(tokens.muted),
            );
            i18n::horizontal_wrapped(ui, |ui| {
                ui.label(crate::i18n::rich(&encrypted.label).size(13.0).strong());
                let latency = format!("{:.1}", encrypted.score);
                ui.label(
                    crate::i18n::rich(i18n::fill("{} ms · {}", &[&latency, &encrypted.endpoint]))
                        .monospace()
                        .size(11.5)
                        .color(tokens.muted),
                );
            });
        }
    });
}

fn progress_card(
    state: &AppState,
    cx: &ViewContext,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    touch: bool,
) {
    components::card(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading(ui, Icon::Gauge, "Progress", tokens);
        ui.add_space(8.0);

        if state.running {
            ui.label(
                crate::i18n::rich(
                    state
                        .stage
                        .map_or("Preparing the benchmark", |stage| stage.label()),
                )
                .size(13.0),
            );
            let (mut done, total) = state.progress;
            if total > 0 {
                done = done.min(total);
            }
            let fraction = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            components::progress_bar(ui, fraction, &i18n::fill("{} of {}", &[&done, &total]));
            ui.add_space(4.0);
            if components::button(ui, "Cancel", ButtonKind::Danger, touch, true).clicked() {
                actions.push(UiAction::Cancel);
            }
            return;
        }

        let Some(result) = &state.result else {
            ui.label(
                crate::i18n::rich("No run yet")
                    .size(15.0)
                    .color(tokens.muted),
            );
            ui.label(
                crate::i18n::rich("The last run's duration, depth and data center appear here.")
                    .size(12.0)
                    .color(tokens.muted),
            );
            return;
        };

        ui.label(crate::i18n::rich("Last run").size(12.0).color(tokens.muted));
        i18n::horizontal_wrapped(ui, |ui| {
            components::metric(
                ui,
                "Duration",
                &format!("{:.1} s", result.duration_secs),
                None,
            );
            components::metric(
                ui,
                "Tested",
                &result.tested.to_string(),
                Some(&i18n::fill("of {} scanned", &[&result.scanned])),
            );
        });
        let profile = result.profile.map_or("Custom", Profile::label);
        let mut detail = i18n::fill_raw("Profile: {}", &[&profile]);
        if let Some(depth) = result.depth {
            detail.push_str(&i18n::fill_raw(
                " · {} cached rounds · {} random lookups",
                &[&depth.cached_rounds, &depth.random_lookups],
            ));
        }
        if let Some(data_center) = &result.data_center {
            detail.push_str(&format!(" · {data_center}"));
        }
        ui.label(
            crate::i18n::rich_visual(detail)
                .monospace()
                .size(11.5)
                .color(tokens.muted),
        );

        if cx.capabilities.is_android() {
            ui.add_space(8.0);
            if components::button(ui, "Share report", ButtonKind::Secondary, touch, true).clicked()
            {
                actions.push(UiAction::ShareReport(
                    crate::gui::actions::ReportFormat::Json,
                ));
            }
        }
    });
}

fn results_card(
    state: &AppState,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    touch: bool,
) {
    components::card(ui, |ui| {
        ui.set_width(ui.available_width());
        i18n::horizontal(ui, |ui| {
            card_heading(ui, Icon::Server, "Top results", tokens);
            ui.with_layout(i18n::trailing_layout(Align::Center), |ui| {
                let measured = state.result.as_ref().map_or(0, |result| result.rows.len());
                let label = i18n::fill("{} measured", &[&measured]);
                ui.label(crate::i18n::rich(label).size(12.0).color(tokens.muted));
            });
        });
        ui.add_space(6.0);

        let Some(result) = &state.result else {
            ui.label(
                crate::i18n::rich("Results appear here after a benchmark.")
                    .size(13.0)
                    .color(tokens.muted),
            );
            return;
        };

        let mut rows: Vec<&Row> = result
            .rows
            .iter()
            .filter(|row| row.recommendable())
            .collect();
        if rows.is_empty() {
            rows = result.rows.iter().collect();
        }
        rows.sort_by(|a, b| a.score.total_cmp(&b.score));

        if rows.is_empty() {
            ui.label(
                crate::i18n::rich("This run did not produce a usable row.")
                    .size(13.0)
                    .color(tokens.muted),
            );
            return;
        }

        if touch {
            touch_result_rows(state, ui, actions, tokens, &rows);
            return;
        }

        let available = ui.available_width();
        let score_width = 78.0;
        let security_width = 112.0;
        let name_width = (available - score_width - security_width - 24.0).max(120.0);

        i18n::horizontal(ui, |ui| {
            ui.add_sized(
                [name_width, 18.0],
                egui::Label::new(crate::i18n::rich("Resolver").size(11.0).color(tokens.muted)),
            );
            ui.add_sized(
                [score_width, 18.0],
                egui::Label::new(crate::i18n::rich("Score").size(11.0).color(tokens.muted)),
            );
            ui.add_sized(
                [security_width, 18.0],
                egui::Label::new(crate::i18n::rich("Security").size(11.0).color(tokens.muted)),
            );
        });

        for row in rows.iter().take(6) {
            let selected = state.selected_row.as_deref() == Some(row.id.as_str());
            i18n::horizontal(ui, |ui| {
                let response = ui.add_sized(
                    [name_width, 26.0],
                    egui::Button::selectable(selected, crate::i18n::rich(&row.label).size(13.0))
                        .wrap_mode(egui::TextWrapMode::Truncate),
                );
                if response.clicked() {
                    actions.push(UiAction::ChooseRow(row.id.clone()));
                }
                ui.add_sized(
                    [score_width, 26.0],
                    egui::Label::new(
                        crate::i18n::rich(format!("{:.1} ms", row.score))
                            .monospace()
                            .size(12.5),
                    )
                    .truncate(),
                );
                components::pill(
                    ui,
                    security_label(row.security_status()),
                    security_tone(row),
                );
            });
        }
    });
}

/// Mobile results: a 48 dp row per resolver instead of a three-column grid. Long labels such
/// as `Current DNS (163.121.128.134)` used to widen the grid and push the security column off
/// the phone screen.
fn touch_result_rows(
    state: &AppState,
    ui: &mut egui::Ui,
    actions: &mut Vec<UiAction>,
    tokens: Tokens,
    rows: &[&Row],
) {
    for row in rows.iter().take(6) {
        let selected = state.selected_row.as_deref() == Some(row.id.as_str());
        let score_width = 74.0;
        let button_width = (ui.available_width() - score_width - 8.0).max(120.0);
        i18n::horizontal(ui, |ui| {
            let response = ui.add_sized(
                [button_width, 48.0],
                egui::Button::selectable(
                    selected,
                    crate::i18n::rich(&row.label).size(14.0).strong(),
                )
                .wrap_mode(egui::TextWrapMode::Truncate)
                // Pin the name to the leading edge; a plain button centres it.
                .right_text(" "),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    selected,
                    i18n::fill("Choose {}", &[&row.label]),
                )
            });
            if response.clicked() {
                actions.push(UiAction::ChooseRow(row.id.clone()));
            }
            ui.with_layout(i18n::trailing_layout(Align::Center), |ui| {
                ui.label(
                    crate::i18n::rich(format!("{:.1} ms", row.score))
                        .monospace()
                        .size(12.5)
                        .color(tokens.text),
                );
            });
        });
        i18n::horizontal_wrapped(ui, |ui| {
            components::pill(
                ui,
                security_label(row.security_status()),
                security_tone(row),
            );
        });
        ui.add_space(4.0);
    }
}

fn security_tone(row: &Row) -> Tone {
    match row.security_status() {
        SecurityStatus::Validated => Tone::Success,
        SecurityStatus::Insecure => Tone::Neutral,
        SecurityStatus::Partial | SecurityStatus::Unknown => Tone::Warning,
        SecurityStatus::BogusAccepted => Tone::Danger,
    }
}

fn security_label(status: SecurityStatus) -> &'static str {
    match status {
        SecurityStatus::Validated => "DNSSEC",
        SecurityStatus::Insecure => "No DNSSEC",
        SecurityStatus::Partial => "DNSSEC partial",
        SecurityStatus::BogusAccepted => "Bogus accepted",
        SecurityStatus::Unknown => "DNSSEC unknown",
    }
}

fn delta_text(recommendation: &Recommendation) -> Option<String> {
    let delta = recommendation.delta_ms?;
    if delta.abs() < 0.5 {
        return Some("Same as your current DNS".to_string());
    }
    let percentage = recommendation
        .delta_pct
        .map(|value| format!(" ({value:.0}%)"))
        .unwrap_or_default();
    if delta > 0.0 {
        let delta = format!("{delta:.1}");
        Some(i18n::fill(
            "{} ms faster than your current DNS{}",
            &[&delta, &percentage],
        ))
    } else {
        let delta = format!("{:.1}", -delta);
        Some(i18n::fill(
            "{} ms slower than your current DNS{}",
            &[&delta, &percentage],
        ))
    }
}

fn join_addresses(addresses: &[IpAddr]) -> String {
    addresses
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
