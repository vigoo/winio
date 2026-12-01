#pragma once

#include <QHash>
#include <QImage>
#include <QString>
#include <QTreeWidget>
#include <cstdint>
#include <memory>

#include "../common.hpp"

class QDragEnterEvent;
class QDragMoveEvent;
class QDropEvent;
class QKeyEvent;
class QMimeData;
class QTreeWidgetItem;

struct WinioTreeView : public QTreeWidget {
    explicit WinioTreeView(QWidget *parent);

    void erase_subtree_from_map(QTreeWidgetItem *item);
    void compute_drop_proposal(
        QPoint const &vp_pos,
        bool &has_target,
        std::uint64_t &target_id,
        std::uint8_t &position
    ) const;

protected:
    QStringList mimeTypes() const override;
    Qt::DropActions supportedDropActions() const override;
    bool dropMimeData(
        QTreeWidgetItem *parent,
        int index,
        QMimeData const *data,
        Qt::DropAction action
    ) override;
    void startDrag(Qt::DropActions supportedActions) override;
    void dragEnterEvent(QDragEnterEvent *event) override;
    void dragMoveEvent(QDragMoveEvent *event) override;
    void dropEvent(QDropEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;

public:
    QHash<std::uint64_t, QTreeWidgetItem *> m_items;
    bool m_programmatic = false;
    bool m_drag_enabled = false;
    std::uint8_t const *m_data = nullptr;
    callback_fn_t<void(bool, std::uint64_t)> m_on_select;
    callback_fn_t<void(std::uint64_t)> m_on_expand;
    callback_fn_t<void(std::uint64_t)> m_on_collapse;
    callback_fn_t<void(std::uint64_t)> m_on_activate;
    callback_fn_t<void(bool, std::uint64_t, double, double)> m_on_context_menu;
    callback_fn_t<void(std::uint64_t, bool, std::uint64_t, std::uint8_t)> m_on_drop;
    callback_fn_t<void(std::int32_t, std::uint8_t, bool)> m_on_key_down;
    callback_fn_t<bool(std::uint64_t)> m_can_drag;
    callback_fn_t<bool(std::uint64_t, bool, std::uint64_t, std::uint8_t)> m_can_drop;
};

std::unique_ptr<WinioTreeView> new_tree_view(QWidget *parent);

void tree_view_set_callbacks(
    WinioTreeView &tree,
    std::uint8_t const *data,
    callback_fn_t<void(bool, std::uint64_t)> on_select,
    callback_fn_t<void(std::uint64_t)> on_expand,
    callback_fn_t<void(std::uint64_t)> on_collapse,
    callback_fn_t<void(std::uint64_t)> on_activate,
    callback_fn_t<void(bool, std::uint64_t, double, double)> on_context_menu,
    callback_fn_t<void(std::uint64_t, bool, std::uint64_t, std::uint8_t)> on_drop,
    callback_fn_t<void(std::int32_t, std::uint8_t, bool)> on_key_down,
    callback_fn_t<bool(std::uint64_t)> can_drag,
    callback_fn_t<bool(std::uint64_t, bool, std::uint64_t, std::uint8_t)> can_drop
);

void tree_view_disconnect(WinioTreeView &tree);

bool tree_view_insert_node(
    WinioTreeView &tree,
    bool has_parent,
    std::uint64_t parent_id,
    std::int32_t index,
    std::uint64_t id,
    QString const &text,
    bool expandable
);
bool tree_view_remove_node(WinioTreeView &tree, std::uint64_t id);
void tree_view_clear(WinioTreeView &tree);
bool tree_view_node_text(WinioTreeView const &tree, std::uint64_t id, QString &out);
bool tree_view_set_node_text(WinioTreeView &tree, std::uint64_t id, QString const &text);
bool tree_view_set_node_icon(WinioTreeView &tree, std::uint64_t id, QImage const &image);
bool tree_view_clear_node_icon(WinioTreeView &tree, std::uint64_t id);
bool tree_view_set_expanded(WinioTreeView &tree, std::uint64_t id, bool expanded);
bool tree_view_is_expanded(WinioTreeView const &tree, std::uint64_t id, bool &out);
bool tree_view_selected(WinioTreeView const &tree, std::uint64_t &out);
bool tree_view_select(WinioTreeView &tree, bool has_id, std::uint64_t id);
bool tree_view_scroll_to(WinioTreeView &tree, std::uint64_t id);
bool tree_view_hit_test(WinioTreeView const &tree, std::int32_t x, std::int32_t y, std::uint64_t &out);
bool tree_view_is_drag_enabled(WinioTreeView const &tree);
void tree_view_set_drag_enabled(WinioTreeView &tree, bool enabled);
