//! Pick 段：候选列表 + 目标档 + 实例名。
//!
//! **可导入的候选才可点**：不可导入的行把 `problems` 逐条列在下面但不接点击——点它只会换来
//! 一条注定被 core 拒绝的命令（`adopt_not_adoptable`），而用户从行上已经看到了原因。
//!
//! 目标档三枚 chip 的**短提示**在选中时立刻换（共享/版本目录档用 `Error` 色）；
//! **后果原文**不在这里——它在 Preview 段逐条画 `plan.notes`（core `target_notes()` 的原文）。

use iced::widget::{button, column, container, row, scrollable};
use iced::{Alignment, Background, Border, Color, Element, Length};

use unlucky_design::color::Role;
use unlucky_design::shape::ShapeScale;
use unlucky_design::spacing::Space as Sp;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{
    AdoptCandidateView, AdoptPlanView, AdoptRootView, AdoptScanView, AdoptTargetView,
    InstanceSource,
};

use crate::app::components::inputs::{text_field, Field};
use crate::app::components::interaction::{self, Interaction};
use crate::app::components::selection::{chip, Chip};
use crate::pages::frame;
use crate::theme::Ui;

use super::super::message::Message;
use super::text::{label, mono, problem_line, target_label, wrapped};
use super::{adopt, AdoptMessage, Form};

/// Pick 段整体。`compact` = 小窗口（见 `PICK_CARD_MIN_HEIGHT`）：只收紧间距与根行内边距，
/// 结构与滚动面不变。
pub(super) fn pick<'a>(
    ui: &'a Ui,
    form: &'a Form,
    scan: Option<&'a AdoptScanView>,
    plan: Option<&'a AdoptPlanView>,
    catalog: Catalog,
    compact: bool,
) -> Element<'a, Message> {
    let Some(scan) = scan else {
        // 扫描还没回来：一行进度文案（不做假进度条）
        return wrapped(
            ui,
            catalog.text(Key::AdoptScanning).to_string(),
            ui.color(Role::OnSurfaceVariant),
        );
    };

    let gap = if compact { Sp::X2 } else { Sp::X3 };
    let mut body = column![]
        .spacing(ui.space(gap))
        .width(Length::Fill)
        .height(Length::Fill);
    // 游戏根选择器（M729）：配置根 / 官方根 / 发现到的其它根。外部根只读，选中 = 重扫一次。
    if !scan.roots.is_empty() {
        body = body.push(root_selector(ui, form, scan, catalog, compact));
        body = body.push(frame::divider(ui).map(Message::Page));
    }
    if scan.is_empty() {
        let dir = scan.versions_dir.display().to_string();
        body = body.push(wrapped(
            ui,
            catalog.render(Key::AdoptEmpty, &[("dir", &dir)]),
            ui.color(Role::OnSurfaceVariant),
        ));
    } else {
        body = body.push(label(ui, catalog.text(Key::AdoptSelectLabel)));
        // 版本列表**独立滚动**：下面的目标档 / 实例名留在滚动区之外，永远完整可见
        // （M729 回归：整段滚动会把「游戏在哪个目录里跑」标题裁半行）。
        body = body.push(
            scrollable(candidate_list(ui, form, scan, catalog))
                .height(Length::Fill)
                .style(frame::scroll_style(ui)),
        );
    }

    body = body.push(frame::divider(ui).map(Message::Page));
    body = body.push(label(ui, catalog.text(Key::AdoptTargetLabel)));
    body = body.push(target_row(ui, form, catalog));
    // 后果原文（契约 §5.2）：共享档 / 版本目录档一被点选就显示 core `target_notes()` 的原文——
    // 这一条来自**零写盘**的自动预检（见 `AdoptMessage::Target` 的落点），不是界面另写的一句。
    if let Some(plan) = plan {
        for note in &plan.notes {
            body = body.push(wrapped(ui, note.clone(), ui.color(Role::OnSurfaceVariant)));
        }
    }
    body = body.push(text_field(
        ui,
        Field::new(form.name.as_str()).label(catalog.text(Key::AdoptNameLabel)),
        |value| adopt(AdoptMessage::Name(value)),
    ));
    body.into()
}

/// 游戏根选择器：一行一个根（来源 + 路径）；选中项就是这次扫描的根。
///
/// 缺省高亮规则：`Form::root` 有值就高亮它；否则高亮这次扫描实际用的根（配置根）。切换只发一次
/// 零写盘的 `Scan`，页面拿回程的候选——本地不判断根里有什么。
fn root_selector<'a>(
    ui: &'a Ui,
    form: &'a Form,
    scan: &'a AdoptScanView,
    catalog: Catalog,
    compact: bool,
) -> Element<'a, Message> {
    let rows = column(
        root_options(form, scan)
            .into_iter()
            .map(|(root, selected)| root_row(ui, root, selected, catalog, compact))
            .collect::<Vec<_>>(),
    )
    .spacing(ui.space(Sp::X1))
    .width(Length::Fill);

    column![label(ui, catalog.text(Key::AdoptRootLabel)), rows]
        .spacing(ui.space(Sp::X1))
        .width(Length::Fill)
        .into()
}

/// 根选择器要画的行与选中态（纯数据，`view` 只照它画）。
///
/// 缺省高亮 = 这次扫描实际用的根（`scan.source_root`）：打开面板时是配置根，换根后由
/// `Form::root` 接管。两个都给不出时（老事件）没有行可画。
fn root_options<'a>(form: &Form, scan: &'a AdoptScanView) -> Vec<(&'a AdoptRootView, bool)> {
    let selected = form.root.as_ref().or(scan.source_root.as_ref());
    scan.roots
        .iter()
        .map(|root| (root, selected == Some(&root.path)))
        .collect()
}

/// 一个可选游戏根：来源 + 路径**同一行**（等宽、可换行）。两行布局会把 Pick 段固定区撑高，
/// 把版本列表的滚动区挤没（M729 布局回归的成因之一）。
fn root_row<'a>(
    ui: &'a Ui,
    root: &'a AdoptRootView,
    selected: bool,
    catalog: Catalog,
    compact: bool,
) -> Element<'a, Message> {
    let body = row![
        frame::text_role(
            ui,
            TypeRole::LabelMedium,
            selected,
            source_label(catalog, root.source),
            ui.color(Role::OnSurfaceVariant),
        )
        .map(Message::Page),
        mono(ui, root.path.display().to_string()),
    ]
    .spacing(ui.space(Sp::X2))
    .width(Length::Fill)
    .align_y(Alignment::Center);
    let radius = ui.radius_dp(ShapeScale::Medium);
    let style = move |_theme: &iced::Theme, status: button::Status| button::Style {
        background: row_fill(ui, Interaction::from_status(status), selected).map(Background::Color),
        text_color: Color::TRANSPARENT,
        border: Border {
            radius,
            ..Border::default()
        },
        shadow: iced::Shadow::default(),
        snap: true,
    };
    // 取样控件（A8 / M537）：与候选行同一入口。这里**直接**写 `tracked` 而不是复用
    // `with_sampler`——`hover_coverage` 按**源码里的出现次数**对账（本文件两个构造点两条），
    // 把它们藏进一个共用包装会让「2 个裸 button / 1 个 tracked」永远对不上。
    interaction::tracked(
        button(
            container(body)
                .width(Length::Fill)
                .padding(ui.space(if compact { Sp::X1 } else { Sp::X2 })),
        )
        .width(Length::Fill)
        .padding(0)
        .style(style)
        .on_press(adopt(AdoptMessage::Root(root.path.clone()))),
        true,
    )
}

/// 根来源的完整说法（与实例页详情卡的 SOURCE 卡同一批 key）。
fn source_label(catalog: Catalog, source: InstanceSource) -> &'static str {
    catalog.text(match source {
        InstanceSource::Configured => Key::InstancesSourceConfigured,
        InstanceSource::Official => Key::InstancesSourceOfficial,
        InstanceSource::Extra => Key::InstancesSourceExtra,
    })
}

/// 候选列表（可滚，定高：列表再长页脚按钮也留在卡里）。
fn candidate_list<'a>(
    ui: &'a Ui,
    form: &'a Form,
    scan: &'a AdoptScanView,
    catalog: Catalog,
) -> Element<'a, Message> {
    let rows = column(
        scan.candidates
            .iter()
            .map(|candidate| candidate_row(ui, form, candidate, catalog))
            .collect::<Vec<_>>(),
    )
    .spacing(ui.space(Sp::X1))
    .width(Length::Fill);

    rows.into()
}

/// 一条候选。
fn candidate_row<'a>(
    ui: &'a Ui,
    form: &'a Form,
    candidate: &'a AdoptCandidateView,
    catalog: Catalog,
) -> Element<'a, Message> {
    let selected = form.selected.as_deref() == Some(candidate.version_id.as_str());

    let mut items = column![row![
        frame::text_role(
            ui,
            TypeRole::BodyLarge,
            selected,
            candidate.version_id.as_str(),
            ui.color(Role::OnSurface),
        )
        .map(Message::Page),
        container(status(ui, candidate, selected, catalog))
            .width(Length::Fill)
            .align_x(Alignment::End),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center)]
    .spacing(ui.space(Sp::X1))
    .width(Length::Fill);

    // 问题逐条（不折叠）：候选阶段就把「为什么不能导入」说清楚
    for problem in &candidate.problems {
        items = items.push(problem_line(ui, problem, catalog));
    }

    // 行体：底色**不在这里**（选中行要跟 hover/pressed 走，见下面 `button` 的样式闭包）。
    // 不可点的行没有交互，静息实色照旧画在这个容器上。
    let radius = ui.radius_dp(ShapeScale::Medium);
    let body = container(items)
        .width(Length::Fill)
        .padding(ui.space(Sp::X2));

    if !candidate.adoptable() {
        // 不可导入的行**不可点**（也就不存在「点了才被告知不行」这条路）
        return body
            .style(move |_theme| container::Style {
                background: row_fill(ui, Interaction::Enabled, selected).map(Background::Color),
                border: Border {
                    radius,
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into();
    }
    // 选中行的底色 = `SecondaryContainer` **叠**状态层（M296）：hover 8% / pressed 10%，
    // 与菜单项 / 列表行 / 导航项同一个入口（`interaction::selected_fill`）——「选中了就不响应」
    // 是死控件，不是 Material。未选中的行背景恒 `None`（逐字节等于 M296 之前）。
    let style = move |_theme: &iced::Theme, status: button::Status| button::Style {
        background: row_fill(ui, Interaction::from_status(status), selected).map(Background::Color),
        text_color: Color::TRANSPARENT,
        border: Border {
            radius,
            ..Border::default()
        },
        shadow: iced::Shadow::default(),
        snap: true,
    };
    let element: Element<'a, Message> = button(body)
        .width(Length::Fill)
        .padding(0)
        .style(style)
        .on_press(adopt(AdoptMessage::Select(candidate.version_id.clone())))
        .into();
    with_sampler(element)
}

/// 候选行套状态取样控件（A8 / M537）：只多出 hover / pressed 的**时间轴**。
///
/// 这一行只读一条入口——[`interaction::selected_fill`]（样式闭包里的 [`row_fill`]）：未选中支恒
/// `None`（静息无底、也不吃状态层），选中支静息是实色 `SecondaryContainer`。两条端点都不许动；
/// 接线的作用只是让「选中行 hover 时那 8% 慢慢浮上来」而不是硬切。
///
/// 不可导入的行**根本走不到这里**（上面提前返回一个不响应的 `container`），所以不需要
/// `enabled` 形的门，也没有取证用的强制态通道（这一页不出强制态图）。
fn with_sampler<'a>(element: Element<'a, Message>) -> Element<'a, Message> {
    interaction::tracked(element, true)
}

/// 一条候选行的底色（`None` = 不画，透出向导卡片的底）。
///
/// - 未选中：恒 `None`——M296 之前行为**逐字节不变**（那时也是 `selected.then(..)`）；
/// - 选中：`SecondaryContainer` 叠状态层（唯一入口 [`interaction::selected_fill`]），
///   静息就是实色、hover 8%、pressed 10%。
///
/// 抽成一个函数是为了让它**可测**：样式闭包拿不到（`Element` 没有内省），而
/// 「选中项在 hover/pressed 下必须变色」是 M296 的判据之一。
fn row_fill(ui: &Ui, state: Interaction, selected: bool) -> Option<Color> {
    selected.then(|| {
        interaction::selected_fill(
            ui,
            state,
            Role::OnSecondaryContainer,
            Role::SecondaryContainer,
        )
    })
}

/// 候选右侧那枚状态（可导入 / N 个问题 / 已被某实例使用）。
fn status<'a>(
    ui: &'a Ui,
    candidate: &AdoptCandidateView,
    selected: bool,
    catalog: Catalog,
) -> Element<'a, Message> {
    if !candidate.adoptable() {
        let count = candidate.problems.len().to_string();
        return wrapped(
            ui,
            catalog.render(Key::AdoptBlocked, &[("count", &count)]),
            ui.color(Role::Error),
        );
    }
    if let Some(name) = candidate.registered.first() {
        return wrapped(
            ui,
            catalog.render(Key::AdoptRegistered, &[("name", name)]),
            ui.color(Role::OnSurfaceVariant),
        );
    }
    if selected {
        return chip(ui, Chip::current(catalog.text(Key::AdoptReady)));
    }
    wrapped(
        ui,
        catalog.text(Key::AdoptReady).to_string(),
        ui.color(Role::OnSurfaceVariant),
    )
}

/// 三枚目标 chip（缺省档在最前；共享 / 版本目录档必须**明确点选**）。
fn target_row<'a>(ui: &'a Ui, form: &'a Form, catalog: Catalog) -> Element<'a, Message> {
    let chips = AdoptTargetView::ALL
        .into_iter()
        .map(|target| {
            chip(
                ui,
                Chip::filter(
                    target_label(target, catalog),
                    form.target == target,
                    adopt(AdoptMessage::Target(target)),
                ),
            )
        })
        .collect::<Vec<_>>();

    column![
        row(chips).spacing(ui.space(Sp::X2)).width(Length::Fill),
        target_hint(ui, form.target, catalog),
    ]
    .spacing(ui.space(Sp::X1))
    .width(Length::Fill)
    .into()
}

/// 目标档的一句话说明（点选后立刻换）。**不是后果原文**：原文在 Preview 段逐条画
/// `plan.notes`（core `target_notes()`）。
fn target_hint<'a>(ui: &'a Ui, target: AdoptTargetView, catalog: Catalog) -> Element<'a, Message> {
    let key = match target {
        AdoptTargetView::InstanceDir => Key::AdoptTargetInstanceDirHint,
        AdoptTargetView::Shared => Key::AdoptTargetSharedHint,
        AdoptTargetView::VersionDir => Key::AdoptTargetVersionDirHint,
    };
    let color = if target.touches_foreign_dir() {
        ui.color(Role::Error)
    } else {
        ui.color(Role::OnSurfaceVariant)
    };
    wrapped(ui, catalog.text(key).to_string(), color)
}

#[cfg(test)]
mod tests;
