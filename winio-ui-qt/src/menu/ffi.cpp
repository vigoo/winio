#include "ffi.hpp"
#include <QIcon>
#include <QPixmap>

QActionPointer action_weak(QAction *action) { return QPointer(action); }

QMenuBar *new_menu_bar(QWidget *window) {
    auto *main_window = static_cast<QMainWindow *>(window);
    return main_window->menuBar();
}

bool menu_bar_exists(QWidget *window) {
    auto *main_window = static_cast<QMainWindow *>(window);
    return main_window->findChild<QMenuBar *>(
               QString(), Qt::FindDirectChildrenOnly) != nullptr;
}

QMenu *menu_bar_add_menu(QMenuBar *menu_bar) {
    return menu_bar->addMenu(QString());
}

QMenu *menu_add_menu(QMenu *menu) { return menu->addMenu(QString()); }

QAction *menu_add_action(QMenu *menu) { return menu->addAction(QString()); }

std::unique_ptr<QActionGroup> new_action_group(QMenu *parent) {
    return std::make_unique<QActionGroup>(parent);
}

QAction *new_action(QMenu *parent) { return new QAction(parent); }

void action_set_icon(QAction &action, QImage const &icon) {
    action.setIcon(QIcon(QPixmap::fromImage(icon)));
}

void action_clear_icon(QAction &action) { action.setIcon(QIcon()); }

void action_set_shortcut(QAction &action, rust::Str seq) {
    action.setShortcutContext(Qt::WindowShortcut);
    action.setShortcut(QKeySequence::fromString(
        QString::fromUtf8(seq.data(), seq.size()), QKeySequence::PortableText));
}

void action_clear_shortcut(QAction &action) {
    action.setShortcut(QKeySequence());
}

QMenu *new_popup_menu() { return new QMenu(); }

void destroy_popup_menu(QMenu *menu) {
    if (menu) {
        menu->hide();
        menu->deleteLater();
    }
}

std::unique_ptr<MenuConnection>
menu_connect_about_to_hide(QMenu &menu, callback_fn_t<void()> callback,
                           std::uint8_t const *data) {
    auto alive = std::make_shared<bool>(true);
    auto conn = QObject::connect(
        &menu, &QMenu::aboutToHide, [&menu, callback, data, alive]() {
            QTimer::singleShot(0, &menu, [callback, data, alive]() {
                if (*alive) {
                    callback(data);
                }
            });
        });
    return std::make_unique<MenuConnection>(std::move(conn), std::move(alive));
}

void menu_popup_at_window(QMenu *menu, QWidget *window, double x, double y) {
    if (!menu || !window) {
        return;
    }
    QWidget *anchor = window;
    if (auto *main_window = qobject_cast<QMainWindow *>(window)) {
        if (auto *central = main_window->centralWidget()) {
            anchor = central;
        }
    }
    menu_popup_at_widget(menu, anchor, x, y);
}

void menu_popup_at_widget(QMenu *menu, QWidget *widget, double x, double y) {
    if (!menu || !widget) {
        return;
    }
    if (auto *top = widget->window()) {
        if (auto *top_wh = top->windowHandle()) {
            menu->winId();
            if (auto *menu_wh = menu->windowHandle()) {
                menu_wh->setTransientParent(top_wh);
            }
        }
    }
    menu->popup(widget->mapToGlobal(QPoint(qRound(x), qRound(y))));
}

std::unique_ptr<MenuConnection>
action_connect_triggered(QAction &action, callback_fn_t<void()> callback,
                         std::uint8_t const *data) {
    auto conn = QObject::connect(&action, &QAction::triggered,
                                 [callback, data](bool) { callback(data); });
    return std::make_unique<MenuConnection>(std::move(conn));
}

void action_remove_from_parent(QAction *action) {
    if (!action) {
        return;
    }
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    const auto objects = action->associatedObjects();
    for (auto *object : objects) {
        if (auto *widget = qobject_cast<QWidget *>(object)) {
            widget->removeAction(action);
        }
    }
#else
    const auto objects = action->associatedWidgets();
    for (auto *widget : objects) {
        widget->removeAction(action);
    }
#endif
    action->deleteLater();
}
