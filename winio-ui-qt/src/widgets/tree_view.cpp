#include "tree_view.hpp"

#include <QByteArray>
#include <QDrag>
#include <QDragEnterEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QHash>
#include <QIcon>
#include <QKeyEvent>
#include <QMimeData>
#include <QPixmap>
#include <QPointer>
#include <QTreeWidgetItem>

namespace {

constexpr char kTreeNodeMime[] = "application/x-winio-tree-node";

std::uint8_t modifiers_to_bits(Qt::KeyboardModifiers mods) {
    std::uint8_t bits = 0;
    if (mods & Qt::ShiftModifier) bits |= 1;
    if (mods & Qt::ControlModifier) bits |= 2;
    if (mods & Qt::AltModifier) bits |= 4;
    if (mods & Qt::MetaModifier) bits |= 8;
    return bits;
}

std::uint64_t item_id(QTreeWidgetItem const *item) {
    if (!item) return 0;
    return item->data(0, Qt::UserRole).toULongLong();
}

bool decode_source_id(QMimeData const *mime, std::uint64_t &out) {
    if (!mime || !mime->hasFormat(QString::fromLatin1(kTreeNodeMime))) {
        return false;
    }
    QByteArray bytes = mime->data(QString::fromLatin1(kTreeNodeMime));
    if (bytes.size() != 8) {
        return false;
    }
    std::uint64_t val = 0;
    for (int i = 0; i < 8; ++i) {
        val |= static_cast<std::uint64_t>(static_cast<unsigned char>(bytes[i])) << (i * 8);
    }
    out = val;
    return val != 0;
}

} // namespace

WinioTreeView::WinioTreeView(QWidget *parent) : QTreeWidget(parent) {
    setColumnCount(1);
    setHeaderHidden(true);
    setUniformRowHeights(true);
    setSelectionMode(QAbstractItemView::SingleSelection);
    setSelectionBehavior(QAbstractItemView::SelectRows);
    setContextMenuPolicy(Qt::CustomContextMenu);
    setEditTriggers(QAbstractItemView::NoEditTriggers);
    setAutoExpandDelay(800);
    setAutoScroll(true);
    setAutoScrollMargin(24);
    setDropIndicatorShown(true);
    setDragEnabled(false);
    setAcceptDrops(false);
    setDragDropMode(QAbstractItemView::NoDragDrop);
    setDefaultDropAction(Qt::MoveAction);

    QObject::connect(this, &QTreeWidget::itemSelectionChanged, this, [this]() {
        if (m_programmatic || !m_data) return;
        auto items = selectedItems();
        if (!items.isEmpty()) {
            m_on_select(m_data, true, item_id(items.first()));
        } else {
            m_on_select(m_data, false, 0);
        }
    });
    QObject::connect(this, &QTreeWidget::itemExpanded, this, [this](QTreeWidgetItem *item) {
        if (m_programmatic || !m_data || !item) return;
        m_on_expand(m_data, item_id(item));
    });
    QObject::connect(this, &QTreeWidget::itemCollapsed, this, [this](QTreeWidgetItem *item) {
        if (m_programmatic || !m_data || !item) return;
        m_on_collapse(m_data, item_id(item));
    });
    QObject::connect(this, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem *item, int) {
        if (!m_data || !item) return;
        m_on_activate(m_data, item_id(item));
    });
    QObject::connect(this, &QWidget::customContextMenuRequested, this, [this](QPoint const &pos) {
        if (!m_data) return;
        // For QAbstractScrollArea subclasses, customContextMenuRequested passes
        // viewport-local coordinates.
        QTreeWidgetItem *item = viewport()->rect().contains(pos) ? itemAt(pos) : nullptr;
        QPoint widget_pos = viewport()->mapTo(this, pos);
        m_on_context_menu(
            m_data,
            item != nullptr,
            item ? item_id(item) : 0,
            static_cast<double>(widget_pos.x()),
            static_cast<double>(widget_pos.y())
        );
    });
}

void WinioTreeView::erase_subtree_from_map(QTreeWidgetItem *item) {
    if (!item) return;
    for (int i = 0; i < item->childCount(); ++i) {
        erase_subtree_from_map(item->child(i));
    }
    m_items.remove(item_id(item));
}

void WinioTreeView::compute_drop_proposal(
    QPoint const &vp_pos,
    bool &has_target,
    std::uint64_t &target_id,
    std::uint8_t &position
) const {
    QTreeWidgetItem *target = itemAt(vp_pos);
    if (!target) {
        has_target = false;
        target_id = 0;
        position = 0; // Into root
        return;
    }
    has_target = true;
    target_id = item_id(target);
    switch (dropIndicatorPosition()) {
    case QAbstractItemView::AboveItem:
        position = 1; // Before
        break;
    case QAbstractItemView::BelowItem:
        position = 2; // After
        break;
    case QAbstractItemView::OnItem:
        position = 0; // Into
        break;
    case QAbstractItemView::OnViewport:
    default: {
        QRect rect = visualItemRect(target);
        if (rect.height() > 0) {
            double rel = static_cast<double>(vp_pos.y() - rect.top()) /
                         static_cast<double>(rect.height());
            if (rel < 0.25) {
                position = 1;
            } else if (rel > 0.75) {
                position = 2;
            } else {
                position = 0;
            }
        } else {
            position = 0;
        }
        break;
    }
    }
}

QStringList WinioTreeView::mimeTypes() const {
    return QStringList{ QString::fromLatin1(kTreeNodeMime) };
}

Qt::DropActions WinioTreeView::supportedDropActions() const {
    return Qt::MoveAction;
}

bool WinioTreeView::dropMimeData(
    QTreeWidgetItem * /*parent*/,
    int /*index*/,
    QMimeData const * /*data*/,
    Qt::DropAction /*action*/
) {
    // Final mutations are always owned by Rust via TreeViewEvent::Drop.
    return false;
}

void WinioTreeView::startDrag(Qt::DropActions /*supportedActions*/) {
    if (!m_drag_enabled || !m_data) return;
    auto items = selectedItems();
    QTreeWidgetItem *item = items.isEmpty() ? currentItem() : items.first();
    if (!item) return;
    std::uint64_t source_id = item_id(item);
    if (source_id == 0 || !m_can_drag(m_data, source_id)) {
        return;
    }
    auto *mime = new QMimeData();
    QByteArray bytes(8, '\0');
    for (int i = 0; i < 8; ++i) {
        bytes[i] = static_cast<char>((source_id >> (i * 8)) & 0xFF);
    }
    mime->setData(QString::fromLatin1(kTreeNodeMime), bytes);

    auto *drag = new QDrag(this);
    drag->setMimeData(mime);
    drag->exec(Qt::MoveAction);
}

void WinioTreeView::dragEnterEvent(QDragEnterEvent *event) {
    std::uint64_t source_id = 0;
    if (m_drag_enabled && m_data && event->source() == this &&
        decode_source_id(event->mimeData(), source_id) && m_items.contains(source_id)) {
        QTreeWidget::dragEnterEvent(event);
        event->setDropAction(Qt::MoveAction);
        event->accept();
    } else {
        event->ignore();
    }
}

void WinioTreeView::dragMoveEvent(QDragMoveEvent *event) {
    std::uint64_t source_id = 0;
    if (!m_drag_enabled || !m_data || event->source() != this ||
        !decode_source_id(event->mimeData(), source_id) || !m_items.contains(source_id)) {
        event->ignore();
        setState(QAbstractItemView::NoState);
        viewport()->update();
        return;
    }
    bool const was_dragging = (state() == QAbstractItemView::DraggingState);
    QTreeWidget::dragMoveEvent(event);
    bool has_target = false;
    std::uint64_t target_id = 0;
    std::uint8_t position = 0;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    QPoint vp_pos = event->position().toPoint();
#else
    QPoint vp_pos = event->pos();
#endif
    compute_drop_proposal(vp_pos, has_target, target_id, position);
    if (m_can_drop(m_data, source_id, has_target, target_id, position)) {
        setState(QAbstractItemView::DraggingState);
        if (!was_dragging) {
            viewport()->update();
        }
        event->setDropAction(Qt::MoveAction);
        event->accept();
    } else {
        event->ignore();
        setState(QAbstractItemView::NoState);
        viewport()->update();
    }
}

void WinioTreeView::dropEvent(QDropEvent *event) {
    stopAutoScroll();
    std::uint64_t source_id = 0;
    if (!m_drag_enabled || !m_data || event->source() != this ||
        !decode_source_id(event->mimeData(), source_id) || !m_items.contains(source_id)) {
        event->ignore();
        setState(QAbstractItemView::NoState);
        viewport()->update();
        return;
    }
    bool has_target = false;
    std::uint64_t target_id = 0;
    std::uint8_t position = 0;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    QPoint vp_pos = event->position().toPoint();
#else
    QPoint vp_pos = event->pos();
#endif
    compute_drop_proposal(vp_pos, has_target, target_id, position);
    if (m_can_drop(m_data, source_id, has_target, target_id, position)) {
        event->setDropAction(Qt::MoveAction);
        event->accept();
        setState(QAbstractItemView::NoState);
        viewport()->update();
        m_on_drop(m_data, source_id, has_target, target_id, position);
    } else {
        event->ignore();
        setState(QAbstractItemView::NoState);
        viewport()->update();
    }
}

void WinioTreeView::keyPressEvent(QKeyEvent *event) {
    QPointer<WinioTreeView> guard(this);
    if (m_data && event) {
        int const key = event->key();
        bool const is_repeat = event->isAutoRepeat();
        m_on_key_down(
            m_data,
            key,
            modifiers_to_bits(event->modifiers()),
            is_repeat
        );
        if (!guard) return;
        if (m_data && !is_repeat && (key == Qt::Key_Return || key == Qt::Key_Enter)) {
            QTreeWidgetItem *cur = currentItem();
            if (cur && cur->isSelected()) {
                m_on_activate(m_data, item_id(cur));
                if (!guard) return;
            }
        }
    }
    QTreeWidget::keyPressEvent(event);
}

std::unique_ptr<WinioTreeView> new_tree_view(QWidget *parent) {
    return std::make_unique<WinioTreeView>(parent);
}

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
) {
    tree.m_data = data;
    tree.m_on_select = std::move(on_select);
    tree.m_on_expand = std::move(on_expand);
    tree.m_on_collapse = std::move(on_collapse);
    tree.m_on_activate = std::move(on_activate);
    tree.m_on_context_menu = std::move(on_context_menu);
    tree.m_on_drop = std::move(on_drop);
    tree.m_on_key_down = std::move(on_key_down);
    tree.m_can_drag = std::move(can_drag);
    tree.m_can_drop = std::move(can_drop);
}

void tree_view_disconnect(WinioTreeView &tree) {
    tree.m_data = nullptr;
    QObject::disconnect(&tree, nullptr, &tree, nullptr);
}

bool tree_view_insert_node(
    WinioTreeView &tree,
    bool has_parent,
    std::uint64_t parent_id,
    std::int32_t index,
    std::uint64_t id,
    QString const &text,
    bool expandable
) {
    QTreeWidgetItem *parent_item = nullptr;
    if (has_parent) {
        auto it = tree.m_items.find(parent_id);
        if (it == tree.m_items.end()) {
            return false;
        }
        parent_item = it.value();
    }
    auto *item = new QTreeWidgetItem();
    item->setText(0, text);
    item->setData(0, Qt::UserRole, QVariant::fromValue<qulonglong>(id));
    item->setData(0, Qt::UserRole + 1, expandable);
    item->setFlags(item->flags() | Qt::ItemIsDragEnabled | Qt::ItemIsDropEnabled);
    if (expandable) {
        item->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
    } else {
        item->setChildIndicatorPolicy(QTreeWidgetItem::DontShowIndicatorWhenChildless);
    }

    tree.m_programmatic = true;
    if (parent_item) {
        int clamped = index < 0 ? 0 : std::min(index, parent_item->childCount());
        parent_item->insertChild(clamped, item);
        parent_item->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
    } else {
        int clamped = index < 0 ? 0 : std::min(index, tree.topLevelItemCount());
        tree.insertTopLevelItem(clamped, item);
    }
    tree.m_items.insert(id, item);
    tree.m_programmatic = false;
    return true;
}

bool tree_view_remove_node(WinioTreeView &tree, std::uint64_t id) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) {
        return false;
    }
    QTreeWidgetItem *item = it.value();
    tree.m_programmatic = true;
    tree.erase_subtree_from_map(item);
    QTreeWidgetItem *parent = item->parent();
    if (parent) {
        parent->removeChild(item);
        if (parent->childCount() == 0 && !parent->data(0, Qt::UserRole + 1).toBool()) {
            parent->setChildIndicatorPolicy(QTreeWidgetItem::DontShowIndicatorWhenChildless);
        }
    } else {
        int idx = tree.indexOfTopLevelItem(item);
        if (idx >= 0) {
            tree.takeTopLevelItem(idx);
        }
    }
    delete item;
    tree.m_programmatic = false;
    return true;
}

void tree_view_clear(WinioTreeView &tree) {
    tree.m_programmatic = true;
    tree.m_items.clear();
    tree.clear();
    tree.m_programmatic = false;
}

bool tree_view_node_text(WinioTreeView const &tree, std::uint64_t id, QString &out) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    out = it.value()->text(0);
    return true;
}

bool tree_view_set_node_text(WinioTreeView &tree, std::uint64_t id, QString const &text) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    it.value()->setText(0, text);
    return true;
}

bool tree_view_set_node_icon(WinioTreeView &tree, std::uint64_t id, QImage const &image) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    it.value()->setIcon(0, QIcon(QPixmap::fromImage(image)));
    return true;
}

bool tree_view_clear_node_icon(WinioTreeView &tree, std::uint64_t id) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    it.value()->setIcon(0, QIcon());
    return true;
}

bool tree_view_set_expanded(WinioTreeView &tree, std::uint64_t id, bool expanded) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    tree.m_programmatic = true;
    it.value()->setExpanded(expanded);
    tree.m_programmatic = false;
    return true;
}

bool tree_view_is_expanded(WinioTreeView const &tree, std::uint64_t id, bool &out) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    out = it.value()->isExpanded();
    return true;
}

bool tree_view_selected(WinioTreeView const &tree, std::uint64_t &out) {
    auto items = tree.selectedItems();
    if (items.isEmpty()) {
        out = 0;
        return false;
    }
    out = item_id(items.first());
    return out != 0;
}

bool tree_view_select(WinioTreeView &tree, bool has_id, std::uint64_t id) {
    tree.m_programmatic = true;
    if (!has_id) {
        tree.clearSelection();
        tree.setCurrentItem(nullptr);
        tree.m_programmatic = false;
        return true;
    }
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) {
        tree.m_programmatic = false;
        return false;
    }
    tree.setCurrentItem(it.value());
    tree.m_programmatic = false;
    return true;
}

bool tree_view_scroll_to(WinioTreeView &tree, std::uint64_t id) {
    auto it = tree.m_items.find(id);
    if (it == tree.m_items.end()) return false;
    QTreeWidgetItem *item = it.value();
    tree.m_programmatic = true;
    for (QTreeWidgetItem *p = item->parent(); p != nullptr; p = p->parent()) {
        if (!p->isExpanded()) {
            p->setExpanded(true);
        }
    }
    tree.m_programmatic = false;
    tree.scrollToItem(item);
    return true;
}

bool tree_view_hit_test(WinioTreeView const &tree, std::int32_t x, std::int32_t y, std::uint64_t &out) {
    QPoint vp = tree.viewport()->mapFrom(&tree, QPoint(x, y));
    if (!tree.viewport()->rect().contains(vp)) {
        out = 0;
        return false;
    }
    QTreeWidgetItem *item = tree.itemAt(vp);
    if (!item) {
        out = 0;
        return false;
    }
    out = item_id(item);
    return out != 0;
}

bool tree_view_is_drag_enabled(WinioTreeView const &tree) {
    return tree.m_drag_enabled;
}

void tree_view_set_drag_enabled(WinioTreeView &tree, bool enabled) {
    tree.m_drag_enabled = enabled;
    tree.setDragEnabled(enabled);
    tree.setAcceptDrops(enabled);
    tree.setDragDropMode(enabled ? QAbstractItemView::DragDrop : QAbstractItemView::NoDragDrop);
    tree.setDefaultDropAction(Qt::MoveAction);
}
