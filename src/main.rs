mod engine;
mod preview;

use constellation::color::{Calibration, Settings};
use engine::{Options, Session, Status};
use fiber::{
    ActivePalette, ActiveScale, AppFrame, ButtonGroup, Command, InputMode, Segments, Setting, Tabs,
    Toggle,
};
use gpui_adaptive_colors::Color;
use gpui_kit::{
    Bounds, Context, Render, Window, WindowBounds, WindowOptions,
    component::{TitleBar, h_flex, v_flex},
    div,
    prelude::*,
    px, size,
};
use gpui_kit::{
    Entity, FontWeight,
    assets::IconName as Glyph,
    base::{Slider, SliderIndicator, SliderThumb, SliderTrack},
    component::{
        Icon,
        slider::{SliderEvent, SliderState},
    },
    relative, rems,
};
use std::{path::PathBuf, time::Duration};

struct Dashboard {
    brightness: Entity<SliderState>,
    gains: [Entity<SliderState>; 3],
    gamma: Entity<SliderState>,
    color_page: bool,
    session: Option<Session>,
    options: Options,
    status: Status,
    error: String,
    config: PathBuf,
    save_error: String,
}
impl Dashboard {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        use gpui_kit::component::Theme;
        Theme::sync_system_appearance(Some(window), cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            cx.notify();
        })
        .detach();
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
            .join("constellation/settings.json");
        let settings = Settings::load(&std::fs::read(&config).unwrap_or_default());
        let brightness = Self::slider_state(cx, 0., 100., settings.brightness as f32, |s, v| {
            s.brightness = v as u8
        });
        let gamma = Self::slider_state(cx, 50., 300., settings.color.gamma as f32, |s, v| {
            s.color.gamma = v
        });
        let gains = std::array::from_fn(|i| {
            Self::slider_state(cx, 0., 100., settings.color.gain[i] as f32, move |s, v| {
                s.color.gain[i] = v as u8
            })
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(125))
                    .await;
                if this
                    .update(cx, |app, cx| {
                        if app.session.is_some() {
                            app.refresh();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            brightness,
            gamma,
            gains,
            color_page: false,
            session: None,
            options: Options {
                settings,
                output: false,
                test_level: None,
            },
            status: Status::default(),
            error: String::new(),
            config,
            save_error: String::new(),
        }
    }
    fn slider_state(
        cx: &mut Context<Self>,
        min: f32,
        max: f32,
        initial: f32,
        apply: impl Fn(&mut Settings, u16) + 'static,
    ) -> Entity<SliderState> {
        let state = cx.new(|_| {
            SliderState::new()
                .min(min)
                .max(max)
                .step(1.)
                .default_value(initial)
        });
        cx.subscribe(&state, move |app, _, event, cx| {
            match event {
                SliderEvent::Change(value) => {
                    apply(&mut app.options.settings, value.start().round() as u16);
                    app.refresh();
                }
                SliderEvent::Release(_) => app.save(),
            }
            cx.notify();
        })
        .detach();
        state
    }
    fn refresh(&mut self) {
        if let Some(session) = &mut self.session {
            match session.update(self.options) {
                Ok(s) => self.status = s,
                Err(e) => {
                    self.session = None;
                    self.error = e.to_string();
                    self.options.output = false;
                    self.options.test_level = None;
                    self.status = Status::default();
                }
            }
        }
    }
    fn save(&mut self) {
        self.save_error = std::fs::create_dir_all(self.config.parent().unwrap())
            .and_then(|_| {
                std::fs::write(
                    &self.config,
                    serde_json::to_vec_pretty(&self.options.settings)?,
                )
            })
            .err()
            .map(|e| format!("Не удалось сохранить: {e}"))
            .unwrap_or_default();
    }
    fn set_capture(&mut self, on: bool) {
        self.error.clear();
        self.status = Status::default();
        self.session = None;
        if on {
            match Session::start(self.options) {
                Ok(session) => self.session = Some(session),
                Err(e) => self.error = e.to_string(),
            }
        } else {
            self.options.output = false;
            self.options.test_level = None;
        }
    }
    fn slider(state: &Entity<SliderState>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = cx.palette();
        let value = state.read(cx).percentage().end;
        Slider::new(state).w_full().child(
            SliderTrack::new(state)
                .w_full()
                .h(px(40.))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    SliderIndicator::new(state)
                        .w_full()
                        .h(px(16.))
                        .relative()
                        .rounded_full()
                        .bg(p.secondary_container)
                        .child(
                            div()
                                .absolute()
                                .h_full()
                                .left_0()
                                .w(relative(value))
                                .rounded_full()
                                .bg(p.primary),
                        )
                        .child(
                            SliderThumb::new(state)
                                .absolute()
                                .top(px(-12.))
                                .left(relative(value))
                                .ml(px(-7.))
                                .w(px(14.))
                                .h(px(40.))
                                .bg(p.surface_low)
                                .rounded_full()
                                .px(px(5.))
                                .cursor_pointer()
                                .child(div().h_full().w(px(4.)).rounded_full().bg(p.primary)),
                        ),
                ),
        )
    }
    fn brightness_control(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = cx.palette();
        let slider = Self::slider(&self.brightness, cx);
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_3()
                            .child(Icon::new(Glyph::Sun).size(px(20.)).text_color(p.primary))
                            .child("Яркость"),
                    )
                    .child(
                        div()
                            .text_color(p.primary)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(rems(1.35))
                            .child(format!("{} %", self.options.settings.brightness)),
                    ),
            )
            .child(div().px_1().child(slider))
    }
    fn calibration(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = cx.palette();
        let color = self.options.settings.color;
        let reset = cx.entity();
        let control = |name: &'static str, text: String, state: &Entity<SliderState>| {
            v_flex()
                .px_5()
                .pt_2()
                .pb_1()
                .bg(p.surface_low)
                .rounded(px(6.))
                .when(name == "Красный", |d| d.rounded_t(px(24.)))
                .when(name == "Гамма", |d| d.rounded_b(px(24.)))
                .child(
                    h_flex().justify_between().child(name).child(
                        div()
                            .text_color(p.primary)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text),
                    ),
                )
                .child(div().px_1().child(Self::slider(state, cx)))
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .pl_3()
                    .child(
                        div()
                            .text_size(cx.scale().small)
                            .text_color(p.primary)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Баланс белого"),
                    )
                    .child(ButtonGroup::new("reset-group").command(
                        Command::new("reset-color", "Сбросить").on_trigger(move |window, cx| {
                            reset.update(cx, |app, cx| {
                                app.options.settings.color = Calibration::default();
                                for state in app.gains.iter().chain([&app.gamma]) {
                                    state.update(cx, |s, cx| s.set_value(100., window, cx));
                                }
                                app.save();
                                app.refresh();
                                cx.notify();
                            })
                        }),
                    )),
            )
            .child(
                v_flex()
                    .gap(px(3.))
                    .children(["Красный", "Зелёный", "Синий"].into_iter().enumerate().map(
                        |(i, name)| control(name, format!("{} %", color.gain[i]), &self.gains[i]),
                    ))
                    .child(control(
                        "Гамма",
                        format!("{:.2}", color.gamma as f32 / 100.).replace('.', ","),
                        &self.gamma,
                    )),
            )
    }
}
impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let scale = cx.scale().clone();
        let width = f32::from(window.viewport_size().width);
        let wide = width >= 840.;
        let compact = width < 480.;
        let active = self.session.is_some();
        let stale = self.status.last.is_some_and(|t| t.elapsed().as_secs() >= 2);
        let live = active && !stale && self.status.frames > 0;
        let label = if !self.error.is_empty() {
            "Не удалось запустить".to_owned()
        } else if !active {
            "Выключен".into()
        } else if stale {
            "Нет новых кадров".into()
        } else if !live {
            "Ожидание кадра".into()
        } else {
            format!("{} кадр/с", self.status.fps)
        };
        let usb = if !self.options.output {
            "Выключена"
        } else if stale {
            "Нет новых данных"
        } else if self.status.usb.is_empty() {
            "Ожидание захвата"
        } else {
            &self.status.usb
        };
        let capture = cx.entity();
        let output = capture.clone();
        let smooth = capture.clone();
        let kms = Toggle::new("kms", "Захват экрана", active)
            .description(label)
            .immediate(true)
            .on_change(move |on, _, cx| {
                capture.update(cx, |app, cx| {
                    app.set_capture(on);
                    cx.notify();
                })
            });
        let strip = Toggle::new("usb", "Лента Skydimo", self.options.output)
            .description(usb.to_owned())
            .immediate(true)
            .on_change(move |on, _, cx| {
                output.update(cx, |app, cx| {
                    app.options.output = on;
                    app.refresh();
                    cx.notify();
                })
            });
        let row = |icon: Glyph, enabled: bool, toggle: Toggle, first: bool| {
            h_flex()
                .gap_4()
                .w_full()
                .px_4()
                .py_3()
                .bg(p.surface_low)
                .rounded_t(if first { px(24.) } else { px(6.) })
                .rounded_b(if first { px(6.) } else { px(24.) })
                .child(
                    h_flex()
                        .size(px(44.))
                        .flex_shrink_0()
                        .justify_center()
                        .rounded(if enabled { px(14.) } else { px(22.) })
                        .bg(if enabled {
                            p.primary
                        } else {
                            p.surface_container
                        })
                        .text_color(if enabled {
                            p.on_primary
                        } else {
                            p.on_surface_variant
                        })
                        .child(Icon::new(icon).size(px(22.))),
                )
                .child(div().flex_1().min_w_0().child(toggle))
        };
        let mode = Segments::new("smooth", self.options.settings.smoothing.to_string())
            .segment("0", "Нет")
            .segment("50", "Мягкое")
            .segment("80", "Плавное")
            .on_change(move |key, _, cx| {
                smooth.update(cx, |app, cx| {
                    app.options.settings.smoothing = key.parse().unwrap();
                    app.save();
                    app.refresh();
                    cx.notify();
                })
            });
        let group = || {
            v_flex()
                .w_full()
                .gap(px(3.))
                .rounded(px(24.))
                .overflow_hidden()
                .flex_shrink_0()
        };
        let heading = |name: &'static str| {
            div()
                .pl_3()
                .mb_2()
                .text_size(scale.small)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.primary)
                .child(name)
        };
        let notice = |text: String| {
            div()
                .p_3()
                .rounded(px(16.))
                .text_size(scale.small)
                .bg(p.error_container)
                .text_color(p.on_error_container)
                .child(text)
        };
        let settings = v_flex()
            .min_w_0()
            .gap_3()
            .child(
                v_flex()
                    .child(heading("Подключение"))
                    .child(
                        group()
                            .child(row(Glyph::Monitor, active, kms, true))
                            .child(row(Glyph::Cable, self.options.output, strip, false)),
                    )
                    .when(!self.error.is_empty(), |d| {
                        d.child(notice(self.error.clone()))
                    }),
            )
            .child(
                v_flex().child(heading("Настройки света")).child(
                    group()
                        .child(
                            div()
                                .px_4()
                                .py_3()
                                .bg(p.surface_low)
                                .rounded_t(px(24.))
                                .rounded_b(px(6.))
                                .child(self.brightness_control(cx)),
                        )
                        .child(
                            div()
                                .px_4()
                                .py_3()
                                .bg(p.surface_low)
                                .rounded_t(px(6.))
                                .rounded_b(px(24.))
                                .child(Setting::new("Сглаживание").below(mode)),
                        ),
                ),
            );
        let page = cx.entity();
        let pattern = cx.entity();
        let navigation = Tabs::new("pages", if self.color_page { "color" } else { "main" })
            .fill(true)
            .tab("main", "Управление")
            .tab("color", "Цвет")
            .on_change(move |key, _, cx| {
                page.update(cx, |app, cx| {
                    app.color_page = key.as_ref() == "color";
                    app.options.test_level = None;
                    app.refresh();
                    cx.notify();
                })
            });
        let test_mode = Segments::new(
            "test-mode",
            match self.options.test_level {
                Some(255) => "white",
                Some(_) => "gray",
                None => "screen",
            },
        )
        .segment("screen", "Экран")
        .segment("white", "Белый")
        .segment("gray", "Серый")
        .on_change(move |key, _, cx| {
            pattern.update(cx, |app, cx| {
                app.options.test_level = match key.as_ref() {
                    "white" => Some(255),
                    "gray" => Some(128),
                    _ => None,
                };
                app.refresh();
                cx.notify();
            })
        });
        let settings = v_flex()
            .min_w_0()
            .gap_3()
            .flex_1()
            .bg(p.surface)
            .rounded_b(px(24.))
            .when_else(
                self.color_page,
                |d| d.rounded_tl(scale.radius_fab),
                |d| d.rounded_tr(scale.radius_fab),
            )
            .when(compact, |d| d.p_2())
            .when(!compact, |d| d.p_4())
            .when_else(
                self.color_page,
                |d| {
                    d.child(self.calibration(cx)).when_else(
                        live,
                        |d| d.child(test_mode),
                        |d| {
                            if self.error.is_empty() {
                                d.child(
                                    div()
                                        .px_3()
                                        .text_size(scale.small)
                                        .text_color(p.on_surface_variant)
                                        .child("Для проверки цвета включите захват экрана"),
                                )
                            } else {
                                d.child(notice(self.error.clone()))
                            }
                        },
                    )
                },
                |d| d.child(settings),
            )
            .when(!self.save_error.is_empty(), |d| {
                d.child(notice(self.save_error.clone()))
            });
        let panel = v_flex()
            .min_w_0()
            .when(wide, |d| d.flex_1().min_h(px(484.)))
            .when(!wide, |d| d.w_full())
            .child(navigation)
            .child(settings);
        let illustration = v_flex()
            .min_w_0()
            .rounded(px(32.))
            .bg(p.primary_container)
            .text_color(p.on_primary_container)
            .items_center()
            .justify_center()
            .when(wide, |d| d.flex_1().px_5().py_8().gap_5())
            .when(!wide, |d| d.w_full().py_4().px_3().gap_2())
            .child(preview::monitor(
                if live {
                    self.status.colors.clone()
                } else {
                    Vec::new()
                },
                p,
                if wide {
                    260.
                } else if compact {
                    154.
                } else {
                    186.
                },
            ))
            .child(
                div()
                    .text_size(scale.small)
                    .font_weight(FontWeight::MEDIUM)
                    .child(if live {
                        "Предпросмотр подсветки"
                    } else {
                        "96 светодиодов"
                    }),
            );
        let content = div()
            .flex()
            .w_full()
            .gap_5()
            .when(!wide, |d| d.flex_col())
            .child(illustration)
            .child(panel);
        AppFrame::new("Constellation").child(
            v_flex()
                .id("dashboard")
                .size_full()
                .overflow_y_scroll()
                .bg(p.surface_low)
                .text_color(p.on_surface)
                .text_size(scale.body)
                .items_center()
                .child(
                    v_flex()
                        .w_full()
                        .max_w(px(1120.))
                        .flex_shrink_0()
                        .when(compact, |d| d.p_3().gap_3())
                        .when(!compact, |d| d.px_6().py_4().gap_3())
                        .child(
                            div()
                                .pl_2()
                                .text_size(if compact { rems(1.65) } else { rems(2.) })
                                .font_weight(FontWeight::MEDIUM)
                                .child("Подсветка экрана"),
                        )
                        .child(content),
                ),
        )
    }
}
fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_adaptive_colors::init(
                gpui_adaptive_colors::Options::new(Color::from_u32(0x7562ed)),
                cx,
            );
            gpui_android_glue::init(cx);
            fiber::init(InputMode::Pointer, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(940.), px(628.)),
                    cx,
                ))),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Dashboard::new(window, cx))
            })
            .expect("Открытие Constellation");
        });
}
