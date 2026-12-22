//! 通用虚拟滚动数据表格、选区状态与增量撤销栈的单元测试。

use taffy::{Dimension, Size, Style};

use super::{
    CommandBar, CommandBarLabels, DataTable, MAX_UNDO_STEPS, RowMeta, TableColumn, TableEvent,
    TableLabels, TableState, UndoStack, table_cell,
};
use crate::appearance::Accent;
use crate::color::Color;
use crate::fonts::FontLibrary;
use crate::scene::Visual;
use crate::ui::{Event, Interaction, Key, KeyCode, KeyPress, Modifiers, Ui};
use crate::widgets::{Look, TextEdit, TextField, WidgetColors, WidgetTheme};

const COLUMNS: [TableColumn<'static>; 2] = [
    TableColumn::fixed("Code", 80.0),
    TableColumn::flex("Value", 1.0),
];

fn labels() -> TableLabels<'static> {
    TableLabels {
        empty: "Empty",
        status: "100,000 items",
        notice: None,
        notice_separator: ", ",
        undo: "Undo",
        selected_count: "2 selected",
        enable: "Enable",
        disable: "Disable",
        delete: "Delete",
        enable_column: "Enabled",
    }
}

fn theme(look: Look) -> WidgetTheme {
    match look {
        Look::Mac => WidgetTheme::mac(WidgetColors::mac(false, Color::rgb(0x00, 0x7A, 0xFF)), 1.0),
        Look::Fluent => WidgetTheme::fluent(WidgetColors::fluent(false, Accent::FLUENT_BLUE), 1.0),
        Look::Plain => {
            WidgetTheme::new(WidgetColors::mac(false, Color::rgb(0x33, 0x6F, 0x33)), 1.0)
        }
    }
}

#[test]
fn virtual_table_only_builds_visible_rows_for_100k_items() {
    let total = 100_000;
    let state = TableState::default();
    let mut text = crate::text::TextPainter::new(FontLibrary::system("zh-CN").unwrap());

    for look in [Look::Mac, Look::Fluent, Look::Plain] {
        let mut interaction: Interaction<TableEvent> = Interaction::new();
        let theme = theme(look);
        let mut built = 0usize;
        let mut ui = Ui::new(&interaction);
        let table = DataTable::new(total, &COLUMNS, &state, 0, labels())
            .enable_column()
            .build(
                &mut ui,
                &theme,
                "table",
                |event| event,
                |index| RowMeta::new(index as u64 + 1, true),
                |ui, index, _meta, _sel| {
                    built += 1;
                    Ok(vec![
                        table_cell(ui, &theme, &format!("k{index}"), false, false)?,
                        table_cell(ui, &theme, "value", false, false)?,
                    ])
                },
            )
            .unwrap();
        let root = ui
            .scene()
            .node(
                Style {
                    size: Size {
                        width: Dimension::length(640.0),
                        height: Dimension::length(480.0),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &[table],
            )
            .unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, &mut text).unwrap();
        interaction.attach(&scene, root, elements).unwrap();

        assert!(
            built > 0 && built <= 32,
            "look={look:?} built {built} rows for 100k items, expected <= 32"
        );
    }
}

#[test]
fn table_state_handles_single_shift_command_and_keyboard_selection() {
    let ids: Vec<u64> = (10..20).collect();
    let mut state = TableState::default();

    state.click(&ids, 2, Modifiers::default());
    assert_eq!(state.selected_indices(&ids), vec![2]);

    // Shift+Click selects inclusive range [2..=5]
    state.click(
        &ids,
        5,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(state.selected_indices(&ids), vec![2, 3, 4, 5]);

    // Cmd/Ctrl+Click toggles row 3 off
    state.click(
        &ids,
        3,
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(state.selected_indices(&ids), vec![2, 4, 5]);

    // Keyboard step down moves to 4 and requests scroll
    let prev_epoch = state.scroll_epoch;
    state.step(&ids, 1, false);
    assert_eq!(state.selected_indices(&ids), vec![4]);
    assert_eq!(state.scroll_target, Some(4));
    assert!(state.scroll_epoch > prev_epoch);

    // Select all & toggle select all
    state.select_all(&ids);
    assert_eq!(state.selected_count(&ids), ids.len());
    state.toggle_select_all(&ids);
    assert_eq!(state.selected_count(&ids), 0);
}

#[test]
fn undo_stack_caps_at_50_steps_and_tracks_notices() {
    let mut stack = UndoStack::new();
    for i in 0..(MAX_UNDO_STEPS + 10) {
        stack.push(i, Some(format!("step {i}")));
    }
    assert_eq!(stack.len(), MAX_UNDO_STEPS);
    assert!(stack.offered());
    assert_eq!(stack.notice(), Some("step 59"));

    // Non-undoable notice keeps history intact
    stack.set_notice("exported");
    assert!(!stack.offered());
    assert!(stack.can_undo());

    // Popped steps start from the newest and drop the oldest 10
    assert_eq!(stack.pop("undone"), Some(59));
    assert_eq!(stack.notice(), Some("undone"));
    let mut last = None;
    while let Some(step) = stack.pop("undone") {
        last = Some(step);
    }
    assert_eq!(last, Some(10));
}

#[test]
fn double_click_and_modifier_click_fire_table_events() {
    let state = TableState::default();
    let theme = theme(Look::Mac);
    let mut interaction: Interaction<TableEvent> = Interaction::new();
    let mut text = crate::text::TextPainter::new(FontLibrary::system("zh-CN").unwrap());

    let mut ui = Ui::new(&interaction);
    let table = DataTable::new(3, &COLUMNS, &state, 0, labels())
        .build(
            &mut ui,
            &theme,
            "t",
            |event| event,
            |index| RowMeta::new(index as u64 + 1, true),
            |ui, index, _meta, _sel| {
                Ok(vec![
                    table_cell(ui, &theme, &format!("c{index}"), false, false)?,
                    table_cell(ui, &theme, "v", false, false)?,
                ])
            },
        )
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(400.0),
                    height: Dimension::length(300.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[table],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, &mut text).unwrap();
    interaction.attach(&scene, root, elements).unwrap();

    let row_key = Key::ROOT.child("t").child(("row", 2_u64));
    let (x, y, w, h) = interaction.rect(row_key).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + w / 2.0,
        y: y + h / 2.0,
    });
    interaction.handle(&Event::PointerDown);
    let first = interaction.handle(&Event::PointerUp).messages;
    assert_eq!(
        first,
        vec![TableEvent::ClickRow {
            index: 1,
            modifiers: Modifiers::default()
        }]
    );

    // Immediate second click triggers ClickRow + DoubleClickRow
    interaction.handle(&Event::PointerDown);
    let second = interaction.handle(&Event::PointerUp).messages;
    assert!(second.contains(&TableEvent::DoubleClickRow {
        index: 1,
        column: Some(1)
    }));

    // Shift+Click passes shift modifier through
    interaction.handle(&Event::ModifiersChanged(Modifiers {
        shift: true,
        ..Modifiers::default()
    }));
    interaction.handle(&Event::PointerDown);
    let shifted = interaction.handle(&Event::PointerUp).messages;
    assert_eq!(
        shifted,
        vec![TableEvent::ClickRow {
            index: 1,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            }
        }]
    );

    // Focused grid handles Cmd+A
    let key_msgs = interaction
        .handle(&Event::Key(KeyPress::new(
            KeyCode::Character("a".to_owned()),
            Modifiers {
                command: true,
                ..Modifiers::default()
            },
        )))
        .messages;
    assert_eq!(key_msgs, vec![TableEvent::SelectAll]);
}

#[test]
fn command_bar_switches_between_normal_and_batch_modes() {
    let theme = theme(Look::Fluent);
    let mut interaction: Interaction<&'static str> = Interaction::new();
    let mut text = crate::text::TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    let labels = CommandBarLabels {
        selected_count: "3 selected",
        enable: "Enable",
        disable: "Disable",
        delete: "Delete",
        clear_selection: "Clear",
    };

    let mut ui = Ui::new(&interaction);
    let bar = CommandBar::new(3, true, labels)
        .build(&mut ui, &theme, &[], &[], Some(("en", "dis")), "del", "clr")
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(600.0),
                    height: Dimension::length(48.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[bar],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, &mut text).unwrap();
    interaction.attach(&scene, root, elements).unwrap();

    for local in [
        "batch-enable",
        "batch-disable",
        "batch-delete",
        "batch-clear",
    ] {
        assert!(
            interaction.rect(Key::ROOT.child(local)).is_some(),
            "{local}"
        );
    }
}

#[test]
fn inline_text_field_fills_column_width_across_looks() {
    let state = TableState::default();
    let mut text = crate::text::TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    let columns = [
        TableColumn::fixed("Word", 140.0),
        TableColumn::flex("Gloss", 1.0),
    ];
    let short = TextEdit::new("词".to_owned());
    let long = TextEdit::new("这是一段很长很长用来验证不会撑破列宽的说明文字".repeat(4));

    for look in [Look::Mac, Look::Fluent, Look::Plain] {
        let theme = theme(look);
        let mut interaction: Interaction<TableEvent> = Interaction::new();
        let mut ui = Ui::new(&interaction);
        let table = DataTable::new(1, &columns, &state, 0, labels())
            .build(
                &mut ui,
                &theme,
                "t",
                |event| event,
                |_| RowMeta::new(1, true),
                |ui, _, _, _| {
                    let w = TextField::new(&short).stretch().build(
                        ui,
                        &theme,
                        "inline-word",
                        |_| TableEvent::ClearSelection,
                        None,
                        None,
                    )?;
                    let g = TextField::new(&long).stretch().build(
                        ui,
                        &theme,
                        "inline-gloss",
                        |_| TableEvent::ClearSelection,
                        None,
                        None,
                    )?;
                    Ok(vec![w, g])
                },
            )
            .unwrap();
        let root = ui
            .scene()
            .node(
                Style {
                    size: Size {
                        width: Dimension::length(640.0),
                        height: Dimension::length(320.0),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &[table],
            )
            .unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, &mut text).unwrap();
        interaction.attach(&scene, root, elements).unwrap();

        let (_, _, w_width, _) = interaction
            .rect(Key::ROOT.child("t").child("inline-word"))
            .unwrap();
        let (_, _, g_width, _) = interaction
            .rect(Key::ROOT.child("t").child("inline-gloss"))
            .unwrap();
        assert!(
            (w_width - 140.0).abs() <= 1.0,
            "look={look:?}: fixed column TextField width={w_width}, expected ~140"
        );
        assert!(
            (350.0..=460.0).contains(&g_width),
            "look={look:?}: flex column TextField width={g_width}, expected to fill column without overflowing"
        );
    }
}
