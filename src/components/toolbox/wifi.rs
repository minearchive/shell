//! The Wi-Fi panel: Wi-Fi on or off, and the networks around to join or leave. It reads
//! AntiWebUI's `shell-network` (NetworkManager) directly.

use anti_webui::{
    prelude::*,
    shell::{network, AccessPoint, NetError, Security},
};
use anti_webui_md3e::{
    components::{button, icon_button, outlined_text_field, sized_icon, styled_switch, SwitchStyle, TextFieldStyle},
    icons::{self, Symbol},
};

use super::{items::ICON_SIZE, PANEL_PADDING, PANEL_WIDTH};
use crate::{state::State, ui::palette};

pub const PANEL_HEIGHT: f32 = 400.0;
const HEADER_HEIGHT: f32 = 40.0;
const ROW_HEIGHT: f32 = 48.0;
const ROW_RADIUS: f32 = 12.0;
const TITLE_SIZE: f32 = 14.0;
const DETAIL_SIZE: f32 = 12.0;

fn strength_icon(ap: &AccessPoint) -> &'static Symbol {
    let locked = ap.security != Security::Open;
    match (ap.strength, locked) {
        (0..34, false) => icons::NETWORK_WIFI_1_BAR,
        (0..34, true) => icons::NETWORK_WIFI_1_BAR_LOCKED,
        (34..67, false) => icons::NETWORK_WIFI_2_BAR,
        (34..67, true) => icons::NETWORK_WIFI_2_BAR_LOCKED,
        (_, false) => icons::NETWORK_WIFI,
        (_, true) => icons::NETWORK_WIFI_LOCKED,
    }
}

/// `back` returns to the controls. Scans each time `open` turns true.
pub fn panel(state: &State, open: impl Fn() -> bool + 'static, back: impl Fn() + 'static) -> Div {
    let net = network();
    let typing = state.typing;
    // The network a password is being asked for, and what is typed.
    let asking = signal(None::<AccessPoint>);
    let password = signal(String::new());
    let joining = signal(None::<String>);
    let message = signal(None::<String>);

    effect(move || {
        if open() {
            untrack(|| message.set(None));
            net.scan().then(|_| {});
        } else {
            untrack(|| asking.set(None));
        }
    });
    // The bar takes the keyboard only while the password is asked for.
    effect(move || typing.set(asking.with(Option::is_some)));

    // ponytail: a wrong password still saves the connection, and later joins use the saved one
    // without asking again; forget it with `nmcli connection delete`. Add a "forget" entry once
    // `shell-network` can delete saved connections.
    let join = move |ap: AccessPoint, secret: Option<String>| {
        joining.set(Some(ap.ssid.clone()));
        message.set(None);
        net.connect(&ap, secret).then(move |result| {
            joining.set(None);
            match result {
                Ok(()) => asking.set(None),
                Err(NetError::NeedsSecret) => {
                    password.set(String::new());
                    asking.set(Some(ap));
                }
                Err(e) => message.set(Some(format!("{}に接続できません: {e}", ap.ssid))),
            }
        });
    };
    let press = move |ap: AccessPoint| {
        if ap.active {
            net.disconnect().then(move |r| {
                if let Err(e) = r {
                    message.set(Some(format!("切断できません: {e}")));
                }
            });
        } else if ap.security == Security::Enterprise && !ap.known {
            message.set(Some("802.1X のネットワークには対応していません".into()));
        } else {
            join(ap, None);
        }
    };
    let submit = move || {
        if let Some(ap) = asking.get_untracked() {
            join(ap, Some(password.get_untracked()));
        }
    };

    let (on_surface, variant) = {
        let (a, b) = (state.clone(), state.clone());
        (move || palette(&a, |t| t.on_surface), move || palette(&b, |t| t.on_surface_variant))
    };
    let wifi_on = Binding::new(
        move || net.wifi_enabled(),
        move |on: bool| {
            net.set_wifi_enabled(on).then(move |r| {
                if let Err(e) = r {
                    message.set(Some(format!("Wi-Fi を切り替えられません: {e}")));
                }
            });
        },
    );

    let header = div()
        .h(HEADER_HEIGHT)
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0)
        .child(icon_button(icons::ARROW_BACK).on_click(move |_| back()))
        .child(text("Wi-Fi").text_size(16.0).flex_1())
        .child(icon_button(icons::REFRESH).on_click(move |_| net.scan().then(|_| {})))
        .child(styled_switch(wifi_on, SwitchStyle::new().disabled_when(move || !net.available())));

    let prompt = dyn_view(move || {
        let Some(ap) = asking.get() else { return div().into_view() };
        div()
            .flex()
            .flex_col()
            .gap(8.0)
            .child(
                outlined_text_field(
                    password,
                    TextFieldStyle::new()
                        .label(format!("{} のパスワード", ap.ssid))
                        .password()
                        .on_submit(move |_| submit()),
                )
                .w_full(),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(8.0)
                    .child(button("キャンセル").on_click(move |_| asking.set(None)))
                    .child(button("接続").on_click(move |_| submit())),
            )
            .into_view()
    });

    let status = text(move || message.get().unwrap_or_default())
        .text_size(DETAIL_SIZE)
        .dyn_style(move |s| if message.with(Option::is_some) { s.text_color(variant()) } else { s.hidden() });

    let colors = state.clone();
    let list = dyn_view(move || {
        if !net.wifi_enabled() {
            return text("Wi-Fi はオフです").text_size(DETAIL_SIZE).into_view();
        }
        let mut list = div().flex().flex_col();
        for ap in net.access_points() {
            let detail = if joining.with(|j| j.as_deref() == Some(&ap.ssid)) {
                "接続中…"
            } else if ap.active {
                "接続済み"
            } else if ap.known {
                "保存済み"
            } else {
                ""
            };
            let (active, colors) = (ap.active, colors.clone());
            let symbol = strength_icon(&ap);
            let ssid = ap.ssid.clone();
            list = list.child(
                div()
                    .h(ROW_HEIGHT)
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(12.0)
                    .px(12.0)
                    .rounded(ROW_RADIUS)
                    .cursor(CursorIcon::Pointer)
                    .dyn_style(move |s| {
                        if active { s.bg(palette(&colors, |t| t.surface_container_high)) } else { s }
                    })
                    .on_click(move |_| press(ap.clone()))
                    .child(sized_icon(symbol, ICON_SIZE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(0.0)
                            .child(text(ssid).text_size(TITLE_SIZE).whitespace_nowrap())
                            .child(text(detail).text_size(DETAIL_SIZE).dyn_style(move |s| {
                                if detail.is_empty() { s.hidden() } else { s.opacity(0.8) }
                            })),
                    ),
            );
        }
        list.into_view()
    });

    div()
        .w(PANEL_WIDTH)
        .h(PANEL_HEIGHT)
        .p(PANEL_PADDING)
        .pb(0.0)
        .flex()
        .flex_col()
        .gap(8.0)
        .dyn_style(move |s| s.text_color(on_surface()))
        .child(header)
        .child(prompt)
        .child(status)
        .child(div().flex_1().min_h(0.0).overflow_y_scroll().child(list))
}
