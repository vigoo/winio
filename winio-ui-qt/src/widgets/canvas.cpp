#include "canvas.hpp"
#include <QApplication>
#include <QBrush>
#include <QCoreApplication>
#include <QFont>
#include <QLinearGradient>
#include <QMetaObject>
#include <QPen>
#include <QPointer>
#include <QRadialGradient>

WinioCanvas::WinioCanvas(QWidget *parent)
    : QWidget(parent), m_paint_callback(std::nullopt),
      m_move_callback(std::nullopt), m_enter_callback(std::nullopt),
      m_leave_callback(std::nullopt), m_press_callback(std::nullopt),
      m_release_callback(std::nullopt), m_wheel_callback(std::nullopt),
      m_key_down_callback(std::nullopt), m_key_up_callback(std::nullopt),
      m_key_char_callback(std::nullopt), m_focus_in_callback(std::nullopt),
      m_focus_out_callback(std::nullopt),
      m_context_menu_callback(std::nullopt), m_buffer() {
    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);
}

WinioCanvas::~WinioCanvas() {
    if (QWidget::mouseGrabber() == this) {
        releaseMouse();
    }
}

std::uint8_t WinioCanvas::next_click_count(QtMouseButton button, QPointF pos,
                                           bool is_dblclk) {
    const int interval = QApplication::doubleClickInterval();
    const double max_dist = QApplication::startDragDistance();
    const bool same = m_click_timer.isValid() &&
                      m_last_click_button == button &&
                      m_click_timer.elapsed() <= interval &&
                      (pos - m_last_click_pos).manhattanLength() <= max_dist;
    std::uint8_t count = 1;
    if (same) {
        count = m_click_count < 255 ? static_cast<std::uint8_t>(m_click_count + 1)
                                    : 255;
        if (is_dblclk && count < 2)
            count = 2;
    } else if (is_dblclk) {
        count = 2;
    }
    m_click_timer.restart();
    m_last_click_button = button;
    m_last_click_pos = pos;
    m_click_count = count;
    return count;
}

void WinioCanvas::paintEvent(QPaintEvent *) {
    QPainter painter(this);
    painter.drawImage(QPointF(0, 0), m_buffer);
}

void WinioCanvas::mouseMoveEvent(QMouseEvent *event) {
    if (m_move_callback) {
        auto &[callback, data] = *m_move_callback;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        auto pos = event->position();
#else
        auto pos = event->localPos();
#endif
        callback(data, pos.x(), pos.y(), pack_qt_modifiers(event->modifiers()));
    }
}

#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
void WinioCanvas::enterEvent(QEnterEvent *event) {
#else
void WinioCanvas::enterEvent(QEvent *event) {
#endif
    QWidget::enterEvent(event);
    if (m_enter_callback) {
        auto &[callback, data] = *m_enter_callback;
        callback(data);
    }
}

void WinioCanvas::leaveEvent(QEvent *event) {
    QWidget::leaveEvent(event);
    if (m_leave_callback) {
        auto &[callback, data] = *m_leave_callback;
        callback(data);
    }
}

void WinioCanvas::mousePressEvent(QMouseEvent *event) {
    if (m_press_callback) {
        auto &[callback, data] = *m_press_callback;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        auto pos = event->position();
#else
        auto pos = event->localPos();
#endif
        auto count = next_click_count(event->button(), pos, false);
        callback(data, event->button(), pos.x(), pos.y(),
                 pack_qt_modifiers(event->modifiers()), count);
    }
}

void WinioCanvas::mouseDoubleClickEvent(QMouseEvent *event) {
    if (m_press_callback) {
        auto &[callback, data] = *m_press_callback;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        auto pos = event->position();
#else
        auto pos = event->localPos();
#endif
        auto count = next_click_count(event->button(), pos, true);
        callback(data, event->button(), pos.x(), pos.y(),
                 pack_qt_modifiers(event->modifiers()), count);
    }
}

void WinioCanvas::mouseReleaseEvent(QMouseEvent *event) {
    if (m_release_callback) {
        auto &[callback, data] = *m_release_callback;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        auto pos = event->position();
#else
        auto pos = event->localPos();
#endif
        std::uint8_t count = m_click_count > 0 ? m_click_count : 1;
        callback(data, event->button(), pos.x(), pos.y(),
                 pack_qt_modifiers(event->modifiers()), count);
    }
}

void WinioCanvas::wheelEvent(QWheelEvent *event) {
    if (m_wheel_callback) {
        auto &[callback, data] = *m_wheel_callback;
        int sign = event->inverted() ? -1 : 1;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        auto pos = event->position();
#else
        auto pos = event->posF();
#endif
        auto pixel_delta = event->pixelDelta();
        bool is_pixels = !pixel_delta.isNull();
        double dx = 0.0;
        double dy = 0.0;
        if (is_pixels) {
            dx = -static_cast<double>(pixel_delta.x()) * sign;
            dy = static_cast<double>(pixel_delta.y()) * sign;
        } else {
            auto angle = event->angleDelta();
            double lines = static_cast<double>(QApplication::wheelScrollLines());
            dx = -static_cast<double>(angle.x()) * sign / 120.0 * lines;
            dy = static_cast<double>(angle.y()) * sign / 120.0 * lines;
        }
        callback(data, dx, dy, is_pixels, pos.x(), pos.y(),
                 pack_qt_modifiers(event->modifiers()));
        event->accept();
    }
}

void WinioCanvas::keyPressEvent(QKeyEvent *event) {
    QPointer<WinioCanvas> guard(this);
    if (m_key_down_callback) {
        auto [callback, data] = *m_key_down_callback;
        callback(data, event->key(), pack_qt_modifiers(event->modifiers()),
                 event->isAutoRepeat());
    }
    if (!guard) {
        return;
    }
    if (m_key_char_callback) {
        auto [callback, data] = *m_key_char_callback;
        callback(data, event->text());
    }
}

void WinioCanvas::keyReleaseEvent(QKeyEvent *event) {
    if (event->isAutoRepeat()) {
        return;
    }
    if (m_key_up_callback) {
        auto &[callback, data] = *m_key_up_callback;
        callback(data, event->key(), pack_qt_modifiers(event->modifiers()));
    }
}

void WinioCanvas::focusInEvent(QFocusEvent *event) {
    QWidget::focusInEvent(event);
    if (m_focus_in_callback) {
        auto &[callback, data] = *m_focus_in_callback;
        callback(data);
    }
}

void WinioCanvas::focusOutEvent(QFocusEvent *event) {
    QWidget::focusOutEvent(event);
    if (m_focus_out_callback) {
        auto &[callback, data] = *m_focus_out_callback;
        callback(data);
    }
}

void WinioCanvas::contextMenuEvent(QContextMenuEvent *event) {
    if (m_context_menu_callback) {
        auto &[callback, data] = *m_context_menu_callback;
        auto pos = event->pos();
        callback(data, static_cast<double>(pos.x()),
                 static_cast<double>(pos.y()));
        event->accept();
    } else {
        QWidget::contextMenuEvent(event);
    }
}

std::unique_ptr<QWidget> new_canvas(QWidget *parent) {
    return std::make_unique<WinioCanvas>(parent);
}

void canvas_register_move_event(
    QWidget &w, callback_fn_t<void(double, double, std::uint8_t)> callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_move_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_enter_event(QWidget &w, callback_fn_t<void()> callback,
                                 std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_enter_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_leave_event(QWidget &w, callback_fn_t<void()> callback,
                                 std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_leave_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_press_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_press_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_release_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_release_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_wheel_event(
    QWidget &w,
    callback_fn_t<void(double, double, bool, double, double, std::uint8_t)>
        callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_wheel_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_key_down_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t, bool)> callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_key_down_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_key_up_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t)> callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_key_up_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_key_char_event(
    QWidget &w, callback_fn_t<void(QString const &)> callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_key_char_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_focus_in_event(QWidget &w, callback_fn_t<void()> callback,
                                    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_focus_in_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_focus_out_event(QWidget &w, callback_fn_t<void()> callback,
                                     std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_focus_out_callback =
        std::make_tuple(std::move(callback), data);
}

void canvas_register_context_menu_event(
    QWidget &w, callback_fn_t<void(double, double)> callback,
    std::uint8_t const *data) {
    static_cast<WinioCanvas &>(w).m_context_menu_callback =
        std::make_tuple(std::move(callback), data);
}

std::unique_ptr<QPainter> canvas_new_painter(QWidget &w) {
    auto &c = static_cast<WinioCanvas &>(w);
    const qreal dpr = w.devicePixelRatioF();
    const QSize expected(std::max(1, qRound(w.width() * dpr)),
                         std::max(1, qRound(w.height() * dpr)));
    if (c.m_buffer.size() != expected ||
        c.m_buffer.format() != QImage::Format_ARGB32_Premultiplied ||
        !qFuzzyCompare(c.m_buffer.devicePixelRatio(), dpr)) {
        c.m_buffer = QImage(expected, QImage::Format_ARGB32_Premultiplied);
        c.m_buffer.setDevicePixelRatio(dpr);
    }
    c.m_buffer.fill(Qt::transparent);
    auto painter = std::make_unique<QPainter>(&c.m_buffer);
    painter->setRenderHint(QPainter::SmoothPixmapTransform, true);
    return painter;
}

std::unique_ptr<QPainter> image_new_painter(QImage &image) {
    auto painter = std::make_unique<QPainter>(&image);
    painter->setRenderHint(QPainter::SmoothPixmapTransform, true);
    return painter;
}

void painter_set_font(QPainter &p, rust::Str family, double size, bool italic,
                      std::uint16_t weight) {
    QFont::Weight qt_weight = QFont::Normal;
    if (weight < 350) {
        qt_weight = QFont::Light;
    } else if (weight < 450) {
        qt_weight = QFont::Normal;
    } else if (weight < 550) {
        qt_weight = QFont::Medium;
    } else if (weight < 650) {
        qt_weight = QFont::DemiBold;
    } else {
        qt_weight = QFont::Bold;
    }
    auto font = QFont{QString::fromUtf8(family.data(), family.size()), -1,
                      qt_weight, italic};
    font.setPixelSize(std::max((int)size, 1));
    p.setFont(font);
}

QSizeF painter_measure_text(QPainter &p, QRectF rect, rust::Str text) {
    auto r = p.boundingRect(rect, QString::fromUtf8(text.data(), text.size()));
    return r.size();
}

void painter_draw_text(QPainter &p, QRectF rect, rust::Str text) {
    QTextOption option{};
    p.drawText(rect, QString::fromUtf8(text.data(), text.size()), option);
}

void painter_set_transform(QPainter &p, WTransform const &t) {
    p.setTransform(QTransform{t.m11, t.m12, t.m21, t.m22, t.m31, t.m32});
}

WTransform painter_get_transform(QPainter const &p) {
    auto t = p.transform();
    return WTransform{t.m11(), t.m12(), t.m21(), t.m22(), t.m31(), t.m32()};
}

void painter_clear(QPainter &p, QColor const &color, double width,
                   double height) {
    p.save();
    p.resetTransform();
    p.setCompositionMode(QPainter::CompositionMode_Source);
    double w = width;
    double h = height;
    if (auto *dev = p.device()) {
        const qreal dpr = dev->devicePixelRatioF();
        if (dpr > 0.0) {
            w = std::max(w, static_cast<double>(dev->width()) / dpr);
            h = std::max(h, static_cast<double>(dev->height()) / dpr);
        }
    }
    p.fillRect(QRectF(0.0, 0.0, w, h), color);
    p.restore();
}

void painter_push_clip(QPainter &p, QRectF const &rect) {
    p.save();
    p.setClipRect(rect, Qt::IntersectClip);
}

void painter_pop_clip(QPainter &p) {
    const QTransform t = p.transform();
    const bool smooth = p.testRenderHint(QPainter::SmoothPixmapTransform);
    p.restore();
    p.setTransform(t);
    p.setRenderHint(QPainter::SmoothPixmapTransform, smooth);
}

void painter_set_smooth_pixmap_transform(QPainter &p, bool enabled) {
    p.setRenderHint(QPainter::SmoothPixmapTransform, enabled);
}

void color_transparent(QColor &c) noexcept { new (&c) QColor{Qt::transparent}; }

bool color_accent(QColor &c) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 6, 0)
    auto accent = QApplication::palette().color(QPalette::Accent);
    new (&c) QColor{accent};
    return true;
#else
    return false;
#endif
}

std::unique_ptr<QGradient> new_gradient_linear(QPointF start, QPointF end) {
    return std::make_unique<QLinearGradient>(start, end);
}

std::unique_ptr<QGradient> new_gradient_radial(QPointF center, double radius,
                                               QPointF origin) {
    return std::make_unique<QRadialGradient>(center, radius, origin);
}

void brush_set_transform(QBrush &b, double m11, double m12, double m21,
                         double m22, double m31, double m32) {
    b.setTransform(QTransform{m11, m12, m21, m22, m31, m32});
}

void painter_draw_image(QPainter &p, QRectF const &target, QImage const &image,
                        QRectF const &source) {
    p.drawImage(target, image, source);
}

std::unique_ptr<QPainterPath> new_path() {
    return std::make_unique<QPainterPath>();
}

void canvas_disconnect(QWidget &w) {
    auto &c = static_cast<WinioCanvas &>(w);
    c.m_paint_callback = std::nullopt;
    c.m_move_callback = std::nullopt;
    c.m_enter_callback = std::nullopt;
    c.m_leave_callback = std::nullopt;
    c.m_press_callback = std::nullopt;
    c.m_release_callback = std::nullopt;
    c.m_wheel_callback = std::nullopt;
    c.m_key_down_callback = std::nullopt;
    c.m_key_up_callback = std::nullopt;
    c.m_key_char_callback = std::nullopt;
    c.m_focus_in_callback = std::nullopt;
    c.m_focus_out_callback = std::nullopt;
    c.m_context_menu_callback = std::nullopt;
}

QRectF canvas_global_bounds(QWidget const &w) {
    qreal dpr = w.devicePixelRatioF();
    if (dpr <= 0.0) {
        dpr = 1.0;
    }
    QPoint top_left = w.mapToGlobal(QPoint(0, 0));
    QSize sz = w.size();
    return QRectF(
        static_cast<double>(top_left.x()) * dpr,
        static_cast<double>(top_left.y()) * dpr,
        static_cast<double>(sz.width()) * dpr,
        static_cast<double>(sz.height()) * dpr);
}

void canvas_post_a11y_wake(rust::Fn<void(std::uint64_t)> callback,
                           std::uint64_t id) {
    if (QCoreApplication *app = QCoreApplication::instance()) {
        QMetaObject::invokeMethod(
            app, [callback, id]() { callback(id); }, Qt::QueuedConnection);
    }
}
