#include "dialog.hpp"
#include <QAbstractButton>
#include <QGuiApplication>
#include <QPlainTextEdit>
#include <QScreen>
#include <QTextEdit>
#include <QTimer>

WinioDialog::WinioDialog(QWidget *owner, bool modal, bool resizable)
    : QDialog(owner), m_resize_callback(std::nullopt),
      m_move_callback(std::nullopt), m_close_callback(std::nullopt),
      m_accept_callback(std::nullopt), m_cancel_callback(std::nullopt),
      m_theme_callback(std::nullopt), m_dpi_callback(std::nullopt),
      m_modal(modal), m_resizable(resizable), m_default_button(nullptr),
      m_alive(std::make_shared<bool>(true)) {
    if (modal) {
        setWindowModality(owner ? Qt::WindowModal : Qt::ApplicationModal);
    } else {
        setWindowModality(Qt::NonModal);
    }
    if (!resizable) {
        setSizeGripEnabled(false);
        setWindowFlag(Qt::MSWindowsFixedSizeDialogHint, true);
    } else {
        setSizeGripEnabled(true);
    }
}

WinioDialog::~WinioDialog() { *m_alive = false; }

void WinioDialog::accept() {
    if (m_accept_callback) {
        auto [callback, data] = *m_accept_callback;
        callback(data);
    }
}

void WinioDialog::reject() {
    if (m_cancel_callback) {
        auto [callback, data] = *m_cancel_callback;
        callback(data);
    }
}

bool WinioDialog::event(QEvent *event) {
    const auto type = event->type();
#if QT_VERSION >= QT_VERSION_CHECK(6, 6, 0)
    const bool dpi_changed = type == QEvent::DevicePixelRatioChange;
#else
    const bool dpi_changed = type == QEvent::ScreenChangeInternal;
#endif
    const bool handled = QDialog::event(event);
    if (dpi_changed) {
        auto alive = m_alive;
        QTimer::singleShot(0, this, [this, alive]() {
            if (!*alive) {
                return;
            }
            if (m_dpi_callback) {
                auto [callback, data] = *m_dpi_callback;
                callback(data);
            }
            if (*alive && m_resize_callback) {
                auto [callback, data] = *m_resize_callback;
                callback(data, width(), height());
            }
        });
    }
    return handled;
}

void WinioDialog::resizeEvent(QResizeEvent *event) {
    QDialog::resizeEvent(event);
    if (m_resize_callback) {
        auto [callback, data] = *m_resize_callback;
        callback(data, width(), height());
    }
}

void WinioDialog::moveEvent(QMoveEvent *event) {
    QDialog::moveEvent(event);
    if (m_move_callback) {
        auto [callback, data] = *m_move_callback;
        auto pos = event->pos();
        callback(data, pos.x(), pos.y());
    }
}

void WinioDialog::closeEvent(QCloseEvent *event) {
    if (m_close_callback) {
        auto [callback, data] = *m_close_callback;
        if (callback(data)) {
            event->ignore();
            return;
        }
    }
    event->accept();
}

void WinioDialog::changeEvent(QEvent *event) {
    QDialog::changeEvent(event);
    auto type = event->type();
    if (type == QEvent::ThemeChange || type == QEvent::PaletteChange ||
        type == QEvent::StyleChange) {
        if (m_theme_callback) {
            auto [callback, data] = *m_theme_callback;
            callback(data);
        }
    }
}

void WinioDialog::keyPressEvent(QKeyEvent *event) {
    if (event->key() == Qt::Key_Escape) {
        reject();
        event->accept();
        return;
    }
    if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) &&
        !(event->modifiers() & (Qt::ControlModifier | Qt::AltModifier))) {
        QWidget *focus = focusWidget();
        const bool multiline_focus =
            qobject_cast<QTextEdit *>(focus) != nullptr ||
            qobject_cast<QPlainTextEdit *>(focus) != nullptr;
        auto *focused_btn = qobject_cast<QAbstractButton *>(focus);
        const bool in_other_button =
            focused_btn != nullptr && focused_btn != m_default_button.data();
        if (!multiline_focus && !in_other_button) {
            if (!m_default_button || m_default_button->isEnabled()) {
                accept();
                event->accept();
                return;
            }
        }
    }
    QDialog::keyPressEvent(event);
}

std::unique_ptr<QDialog> new_dialog(QWidget *owner, bool modal,
                                    bool resizable) {
    return std::make_unique<WinioDialog>(owner, modal, resizable);
}

void dialog_set_visible(QDialog &d, bool visible) {
    auto &wd = static_cast<WinioDialog &>(d);
    if (visible) {
        if (!wd.m_resizable && wd.minimumSize() != wd.maximumSize()) {
            wd.setFixedSize(wd.size());
        }
        if (wd.m_modal) {
            wd.open();
        } else {
            wd.show();
            wd.raise();
            wd.activateWindow();
        }
    } else {
        wd.hide();
    }
}

void dialog_set_size(QDialog &d, int width, int height) {
    auto &wd = static_cast<WinioDialog &>(d);
    if (!wd.m_resizable) {
        wd.setFixedSize(width, height);
    } else {
        wd.resize(width, height);
    }
}

void dialog_set_default_button(QDialog &d, QWidget *button) {
    auto &wd = static_cast<WinioDialog &>(d);
    if (wd.m_default_button) {
        wd.m_default_button->setDefault(false);
        wd.m_default_button = nullptr;
    }
    if (auto *btn = qobject_cast<QPushButton *>(button)) {
        btn->setAutoDefault(true);
        btn->setDefault(true);
        wd.m_default_button = btn;
    }
}

void dialog_center_on_owner(QDialog &d) {
    QRect target;
    QScreen *screen = nullptr;
    if (QWidget *owner = d.parentWidget()) {
        target = owner->frameGeometry();
        screen = owner->screen();
    }
    if (!screen) {
        screen = d.screen();
    }
    if (!screen) {
        screen = QGuiApplication::primaryScreen();
    }
    QRect avail = screen ? screen->availableGeometry() : QRect(0, 0, 800, 600);
    if (target.isNull()) {
        target = avail;
    }
    const QSize sz = d.size();
    int x = target.x() + (target.width() - sz.width()) / 2;
    int y = target.y() + (target.height() - sz.height()) / 2;
    x = qBound(avail.left(), x, qMax(avail.left(), avail.right() - sz.width() + 1));
    y = qBound(avail.top(), y, qMax(avail.top(), avail.bottom() - sz.height() + 1));
    d.move(x, y);
}

void dialog_destroy(QDialog &d) {
    auto &wd = static_cast<WinioDialog &>(d);
    *wd.m_alive = false;
    wd.m_resize_callback = std::nullopt;
    wd.m_move_callback = std::nullopt;
    wd.m_close_callback = std::nullopt;
    wd.m_accept_callback = std::nullopt;
    wd.m_cancel_callback = std::nullopt;
    wd.m_theme_callback = std::nullopt;
    wd.m_dpi_callback = std::nullopt;
    wd.hide();
    wd.deleteLater();
}

void dialog_register_resize_event(QDialog &d,
                                  callback_fn_t<void(int, int)> callback,
                                  std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_resize_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_move_event(QDialog &d,
                                callback_fn_t<void(int, int)> callback,
                                std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_move_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_close_event(QDialog &d, callback_fn_t<bool()> callback,
                                 std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_close_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_accept_event(QDialog &d, callback_fn_t<void()> callback,
                                  std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_accept_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_cancel_event(QDialog &d, callback_fn_t<void()> callback,
                                  std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_cancel_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_theme_event(QDialog &d, callback_fn_t<void()> callback,
                                 std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_theme_callback =
        std::make_tuple(std::move(callback), data);
}

void dialog_register_dpi_event(QDialog &d, callback_fn_t<void()> callback,
                               std::uint8_t const *data) {
    static_cast<WinioDialog &>(d).m_dpi_callback =
        std::make_tuple(std::move(callback), data);
}
