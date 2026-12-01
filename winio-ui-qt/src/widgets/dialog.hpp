#pragma once

#include "../common.hpp"
#include <QCloseEvent>
#include <QDialog>
#include <QEvent>
#include <QKeyEvent>
#include <QMoveEvent>
#include <QPointer>
#include <QPushButton>
#include <QResizeEvent>
#include <QWidget>
#include <memory>

struct WinioDialog : public QDialog {
    callback_t<void(int, int)> m_resize_callback;
    callback_t<void(int, int)> m_move_callback;
    callback_t<bool()> m_close_callback;
    callback_t<void()> m_accept_callback;
    callback_t<void()> m_cancel_callback;
    callback_t<void()> m_theme_callback;
    callback_t<void()> m_dpi_callback;
    bool m_modal;
    bool m_resizable;
    QPointer<QPushButton> m_default_button;
    std::shared_ptr<bool> m_alive;

    WinioDialog(QWidget *owner, bool modal, bool resizable);
    ~WinioDialog() override;

    void accept() override;
    void reject() override;

protected:
    bool event(QEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;
    void moveEvent(QMoveEvent *event) override;
    void closeEvent(QCloseEvent *event) override;
    void changeEvent(QEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
};

std::unique_ptr<QDialog> new_dialog(QWidget *owner, bool modal, bool resizable);

STATIC_CAST_ASSERT(QDialog, QWidget);

void dialog_set_visible(QDialog &d, bool visible);
void dialog_set_size(QDialog &d, int width, int height);
void dialog_set_default_button(QDialog &d, QWidget *button);
void dialog_center_on_owner(QDialog &d);
void dialog_destroy(QDialog &d);

void dialog_register_resize_event(QDialog &d,
                                  callback_fn_t<void(int, int)> callback,
                                  std::uint8_t const *data);
void dialog_register_move_event(QDialog &d,
                                callback_fn_t<void(int, int)> callback,
                                std::uint8_t const *data);
void dialog_register_close_event(QDialog &d, callback_fn_t<bool()> callback,
                                 std::uint8_t const *data);
void dialog_register_accept_event(QDialog &d, callback_fn_t<void()> callback,
                                  std::uint8_t const *data);
void dialog_register_cancel_event(QDialog &d, callback_fn_t<void()> callback,
                                  std::uint8_t const *data);
void dialog_register_theme_event(QDialog &d, callback_fn_t<void()> callback,
                                 std::uint8_t const *data);
void dialog_register_dpi_event(QDialog &d, callback_fn_t<void()> callback,
                               std::uint8_t const *data);
