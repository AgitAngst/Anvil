#!/usr/bin/env python3
"""Проверка дерева доступности витрины gpui-kit-gallery (задача 4.3).

Вход — JSON от `Window::debug_a11y_tree_json` (витрина пишет его в файл из
env `ANVIL_GPUI_A11Y_DUMP` при каждом рендере). Каждый файл — одно дерево
(одна страница, один язык): дубли проверяются внутри файла.

Падает (код 1), если:
- у узла нет роли или имя пустое;
- два разных действия (роли ACTION_ROLES, включая отключённые без on_action)
  носят одно имя — диктор их не различит;
- `frame.tab_stop_count` не равен числу узлов с Focus в on_action.

Дубли имён у не-действий (Label, Heading, ProgressIndicator, группы
TabList/RadioGroup и т.п.) не падают: это не остановки Tab и не действия —
например, заголовок «Сборка» и индикатор «Сборка» читаются в своём контексте.

Использование: python check_a11y_tree.py dump1.json [dump2.json ...]
Самопроверка без живого окна: python check_a11y_tree.py --self-test
"""

import json
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

ACTION_ROLES = {
    "Button",
    "RadioButton",
    "Tab",
    "ListItem",
    "Switch",
    "Checkbox",
    "ComboBox",
    "TextInput",
    "MenuItem",
    "Link",
    "Slider",
    "SpinButton",
}


def check_dump(data):
    """Список нарушений по одному дампу (пустой — дерево чисто)."""
    errors = []
    nodes = data.get("nodes")
    if not isinstance(nodes, dict) or not nodes:
        return ["нет узлов nodes (не дамп debug_a11y_tree_json?)"]

    by_action_label = defaultdict(list)
    focus_count = 0
    for key, node in nodes.items():
        aria = node.get("aria") or {}
        role = aria.get("role")
        label = aria.get("label")
        where = f"{key} element_id={node.get('element_id')!r} role={role!r}"
        if not role:
            errors.append(f"узел без роли: {where}")
        if label is None or not str(label).strip():
            errors.append(f"узел без имени: {where}")
        if role in ACTION_ROLES and label:
            by_action_label[str(label)].append(where)
        if "Focus" in (aria.get("on_action") or []):
            focus_count += 1

    for label, where_list in sorted(by_action_label.items()):
        if len(where_list) > 1:
            errors.append(f"имя {label!r} у {len(where_list)} разных действий:")
            errors.extend(f"    {w}" for w in where_list)

    frame = data.get("frame") or {}
    tab_stops = frame.get("tab_stop_count")
    if tab_stops is None:
        errors.append("нет frame.tab_stop_count — число остановок Tab не проверить")
    elif tab_stops != focus_count:
        errors.append(f"tab_stop_count={tab_stops}, а фокусируемых узлов по дереву {focus_count}")
    return errors


def run_self_test():
    def dump(nodes, tab_stops):
        return {"frame": {"tab_stop_count": tab_stops}, "nodes": nodes}

    def node(role, label, element_id, on_action=None):
        aria = {"role": role, "label": label}
        if on_action:
            aria["on_action"] = on_action
        return {"element_id": element_id, "aria": aria}

    cases = [
        # (имя, дамп, ожидается_ошибка)
        ("чистое дерево", dump({
            "a": node("Button", "Сохранить", 'Name("save")', ["Click", "Focus"]),
            "b": node("Label", "Сохранить", 'Name("save-key")'),  # не-действие: дубль дозволен
        }, 1), False),
        ("дубль имён у разных действий", dump({
            "a": node("Button", "Настройки", 'Name("gear")', ["Click", "Focus"]),
            "b": node("Button", "Настройки", 'Name("open")', ["Click", "Focus"]),
        }, 2), True),
        ("дубль роли Button и Tab", dump({
            "a": node("Tab", "Компоненты", 'NamedInteger("pages", 0)', ["Click", "Focus"]),
            "b": node("Button", "Компоненты", 'NamedInteger("side", 0)', ["Click", "Focus"]),
        }, 2), True),
        ("пустое имя", dump({
            "a": node("Button", "", 'Name("x")', ["Click", "Focus"]),
        }, 1), True),
        ("нет роли", dump({
            "a": {"element_id": 'Name("x")', "aria": {"label": "X"}},
        }, 0), True),
        ("tab_stop расходится", dump({
            "a": node("Button", "OK", 'Name("ok")', ["Click", "Focus"]),
        }, 5), True),
    ]
    failed = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, data, expect_error in cases:
            path = Path(tmp) / "case.json"
            path.write_text(json.dumps(data), encoding="utf-8")
            errors = check_file(path)
            ok = bool(errors) == expect_error
            failed += 0 if ok else 1
            print(f"{'ok  ' if ok else 'FAIL'} {name}: "
                  f"{'ошибка найдена' if errors else 'чисто'}")
    print(f"self-test: {len(cases) - failed}/{len(cases)}")
    return 1 if failed else 0


def check_file(path):
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001 - пользователю нужна причина отказа
        return [f"не читается JSON: {exc}"]
    return check_dump(data)


def main(argv):
    if argv == ["--self-test"]:
        return run_self_test()
    if not argv:
        print("usage: check_a11y_tree.py [--self-test] dump.json [dump.json ...]", file=sys.stderr)
        return 2
    bad = 0
    for name in argv:
        errors = check_file(name)
        if errors:
            bad += 1
            print(f"FAIL {name}")
            for error in errors:
                print(f"  {error}")
        else:
            data = json.loads(Path(name).read_text(encoding="utf-8"))
            print(f"PASS {name} nodes={data['frame'].get('node_count', len(data.get('nodes', {})))} "
                  f"tab_stops={data['frame'].get('tab_stop_count')}")
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
