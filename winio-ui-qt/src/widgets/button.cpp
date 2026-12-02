#include "button.hpp"
#include <QFontMetrics>
#include <QIcon>
#include <QPainter>
#include <QPainterPath>
#include <QPalette>
#include <QPixmap>
#include <QStyle>
#include <QStyleOptionToolButton>
#include <algorithm>

namespace {

constexpr std::uint8_t kStyleStandard = 0;
constexpr std::uint8_t kStyleTool = 1;
constexpr std::uint8_t kStyleCompact = 2;
constexpr std::uint8_t kStyleSegmentLeft = 3;
constexpr std::uint8_t kStyleSegmentMiddle = 4;
constexpr std::uint8_t kStyleSegmentRight = 5;

QColor blend_color(QColor const &a, QColor const &b, qreal t) {
    return QColor::fromRgbF(
        a.redF() * (1.0 - t) + b.redF() * t,
        a.greenF() * (1.0 - t) + b.greenF() * t,
        a.blueF() * (1.0 - t) + b.blueF() * t,
        a.alphaF() * (1.0 - t) + b.alphaF() * t);
}

QPainterPath segment_path(QRectF const &r, bool round_left, bool round_right,
                          qreal radius) {
    QPainterPath path;
    qreal const rad = std::min({radius, r.width() * 0.5, r.height() * 0.5});
    qreal const rl = round_left ? rad : 0.0;
    qreal const rr = round_right ? rad : 0.0;

    path.moveTo(r.left() + rl, r.top());
    path.lineTo(r.right() - rr, r.top());
    if (rr > 0.0) {
        path.arcTo(QRectF(r.right() - 2.0 * rr, r.top(), 2.0 * rr, 2.0 * rr),
                   90.0, -90.0);
    }
    path.lineTo(r.right(), r.bottom() - rr);
    if (rr > 0.0) {
        path.arcTo(QRectF(r.right() - 2.0 * rr, r.bottom() - 2.0 * rr,
                          2.0 * rr, 2.0 * rr),
                   0.0, -90.0);
    }
    path.lineTo(r.left() + rl, r.bottom());
    if (rl > 0.0) {
        path.arcTo(QRectF(r.left(), r.bottom() - 2.0 * rl, 2.0 * rl, 2.0 * rl),
                   270.0, -90.0);
    }
    path.lineTo(r.left(), r.top() + rl);
    if (rl > 0.0) {
        path.arcTo(QRectF(r.left(), r.top(), 2.0 * rl, 2.0 * rl), 180.0, -90.0);
    }
    path.closeSubpath();
    return path;
}

class WinioPushButton : public QPushButton {
public:
    explicit WinioPushButton(QWidget *parent) : QPushButton(parent) {}

    void set_winio_style(std::uint8_t style) {
        if (m_style == style) {
            return;
        }
        m_style = style;
        setAttribute(Qt::WA_Hover, style != kStyleStandard);
        setFlat(style == kStyleTool);
        updateGeometry();
        update();
    }

    QSize sizeHint() const override {
        if (m_style == kStyleStandard) {
            return QPushButton::sizeHint();
        }
        return compact_size_hint();
    }

    QSize minimumSizeHint() const override {
        if (m_style == kStyleStandard) {
            return QPushButton::minimumSizeHint();
        }
        return compact_size_hint();
    }

protected:
    void paintEvent(QPaintEvent *ev) override {
        if (m_style == kStyleStandard) {
            QPushButton::paintEvent(ev);
            return;
        }

        if (m_style == kStyleTool) {
            QPainter p(this);
            QStyleOptionToolButton opt;
            opt.initFrom(this);
            opt.state |= QStyle::State_AutoRaise;
            if (isDown()) {
                opt.state |= QStyle::State_Sunken;
            }
            if (isChecked()) {
                opt.state |= QStyle::State_On | QStyle::State_Sunken;
            }
            if (underMouse() && isEnabled()) {
                opt.state |= QStyle::State_MouseOver;
                if (!isDown() && !isChecked()) {
                    opt.state |= QStyle::State_Raised;
                }
            }
            opt.subControls = QStyle::SC_ToolButton;
            opt.activeSubControls = QStyle::SC_ToolButton;
            opt.toolButtonStyle = icon().isNull() ? Qt::ToolButtonTextOnly
                                                  : Qt::ToolButtonTextBesideIcon;
            opt.text = text();
            opt.icon = icon();
            opt.iconSize = iconSize();
            opt.font = font();
            style()->drawComplexControl(QStyle::CC_ToolButton, &opt, &p, this);
            return;
        }

        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);

        QPalette const pal = palette();
        QColor const window_bg = pal.color(QPalette::Window);
        QColor const base_bg = pal.color(QPalette::Base);
        QColor const button_bg = pal.color(QPalette::Button);
        QColor const accent = pal.color(QPalette::Highlight);
        QColor const mid = pal.color(QPalette::Mid);
        QColor const text_col = isEnabled()
                                    ? pal.color(QPalette::ButtonText)
                                    : pal.color(QPalette::Disabled,
                                                QPalette::ButtonText);

        bool const checked = isChecked();
        bool const pressed = isDown();
        bool const hovered = underMouse() && isEnabled();

        if (m_style == kStyleCompact) {
            QRectF const r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
            QPainterPath const path = segment_path(r, true, true, 4.0);

            QColor fill;
            QColor border;
            if (checked) {
                fill = accent;
                fill.setAlpha(pressed ? 95 : (hovered ? 84 : 68));
                border = accent;
                border.setAlpha(hovered ? 235 : 195);
            } else if (pressed) {
                fill = button_bg;
                fill.setAlpha(210);
                border = mid;
                border.setAlpha(185);
            } else if (hovered) {
                fill = blend_color(window_bg, button_bg, 0.7);
                border = mid;
                border.setAlpha(175);
            } else {
                fill = blend_color(window_bg, base_bg, 0.25);
                border = mid;
                border.setAlpha(120);
            }

            p.fillPath(path, fill);
            p.setPen(QPen(border, 1.0));
            p.drawPath(path);

            QFont f = font();
            if (checked) {
                f.setWeight(QFont::DemiBold);
            }
            p.setFont(f);
            QColor fg = text_col;
            if (!checked && isEnabled()) {
                fg.setAlpha(220);
            }
            p.setPen(fg);
            draw_content(p, f);
            return;
        }

        // Connected segmented control (SegmentLeft / SegmentMiddle / SegmentRight)
        bool const is_left = m_style == kStyleSegmentLeft;
        bool const is_right = m_style == kStyleSegmentRight;
        QRectF r = QRectF(rect()).adjusted(
            is_left ? 0.5 : 0.0, 0.5, is_right ? -0.5 : 0.0, -0.5);
        QPainterPath const path = segment_path(r, is_left, is_right, 4.5);

        QColor fill;
        if (checked) {
            fill = accent;
            fill.setAlpha(pressed ? 105 : (hovered ? 88 : 74));
        } else if (pressed) {
            fill = button_bg;
        } else if (hovered) {
            fill = blend_color(window_bg, button_bg, 0.65);
        } else {
            fill = blend_color(window_bg, base_bg, 0.35);
        }
        p.fillPath(path, fill);

        if (checked) {
            QColor active_border = accent;
            active_border.setAlpha(210);
            p.setPen(QPen(active_border, 1.0));
            p.drawPath(path);
        } else {
            QColor seam = mid;
            seam.setAlpha(125);
            p.setPen(QPen(seam, 1.0));
            // Draw outer edges only so adjacent segments share a crisp 1px seam.
            if (is_left) {
                qreal const rad = std::min({4.5, r.width() * 0.5, r.height() * 0.5});
                QPainterPath outer;
                outer.moveTo(r.right(), r.top());
                outer.lineTo(r.left() + rad, r.top());
                if (rad > 0.0) {
                    outer.arcTo(QRectF(r.left(), r.top(), 2.0 * rad, 2.0 * rad),
                                90.0, 90.0);
                }
                outer.lineTo(r.left(), r.bottom() - rad);
                if (rad > 0.0) {
                    outer.arcTo(
                        QRectF(r.left(), r.bottom() - 2.0 * rad, 2.0 * rad, 2.0 * rad),
                        180.0, 90.0);
                }
                outer.lineTo(r.right(), r.bottom());
                p.drawPath(outer);
            } else if (is_right) {
                p.drawLine(QPointF(r.left() + 0.5, r.top()),
                           QPointF(r.left() + 0.5, r.bottom()));
                QPainterPath outer = segment_path(r, false, true, 4.5);
                p.drawPath(outer);
            } else {
                p.drawLine(QPointF(r.left(), r.top()),
                           QPointF(r.right(), r.top()));
                p.drawLine(QPointF(r.left(), r.bottom()),
                           QPointF(r.right(), r.bottom()));
                p.drawLine(QPointF(r.left() + 0.5, r.top()),
                           QPointF(r.left() + 0.5, r.bottom()));
            }
        }

        QFont f = font();
        if (checked) {
            f.setWeight(QFont::DemiBold);
        }
        p.setFont(f);
        QColor fg = text_col;
        if (!checked && !hovered && isEnabled()) {
            fg.setAlpha(195);
        }
        p.setPen(fg);
        draw_content(p, f);
    }

private:
    void draw_content(QPainter &p, QFont const &f) const {
        QString const label = text();
        QIcon const ic = icon();
        if (ic.isNull()) {
            p.drawText(rect(), Qt::AlignCenter, label);
            return;
        }
        QSize const isz = iconSize();
        QFontMetrics const fm(f);
        int const text_w = label.isEmpty() ? 0 : fm.horizontalAdvance(label);
        int const gap = label.isEmpty() ? 0 : 4;
        int const total_w = isz.width() + gap + text_w;
        int const start_x = rect().left() + (rect().width() - total_w) / 2;
        int const icon_y = rect().top() + (rect().height() - isz.height()) / 2;
        QIcon::Mode const mode =
            isEnabled() ? QIcon::Normal : QIcon::Disabled;
        QIcon::State const st = isChecked() ? QIcon::On : QIcon::Off;
        ic.paint(&p, QRect(start_x, icon_y, isz.width(), isz.height()),
                 Qt::AlignCenter, mode, st);
        if (!label.isEmpty()) {
            p.drawText(QRect(start_x + isz.width() + gap, rect().top(), text_w,
                             rect().height()),
                       Qt::AlignVCenter | Qt::AlignLeft, label);
        }
    }
    QSize compact_size_hint() const {
        QFont f = font();
        if (m_style >= kStyleSegmentLeft) {
            f.setWeight(QFont::DemiBold);
        }
        QFontMetrics const fm(f);
        int text_w = fm.horizontalAdvance(text());
        int icon_w = icon().isNull() ? 0 : (iconSize().width() + (text_w > 0 ? 4 : 0));
        int h = std::max(fm.height() + 6, 24);
        int pad = (m_style == kStyleTool) ? 14 : (m_style == kStyleCompact ? 18 : 20);
        int min_w = (m_style == kStyleTool) ? 26 : (m_style == kStyleCompact ? 34 : 52);
        return QSize(std::max(text_w + icon_w + pad, min_w), h);
    }

    std::uint8_t m_style = kStyleStandard;
};

} // namespace

std::unique_ptr<QPushButton> new_push_button(QWidget *parent) {
    return std::make_unique<WinioPushButton>(parent);
}

std::unique_ptr<QPushButton> new_toggle_button(QWidget *parent) {
    auto button = std::make_unique<WinioPushButton>(parent);
    button->setCheckable(true);
    return button;
}

std::unique_ptr<QCheckBox> new_check_box(QWidget *parent) {
    return std::make_unique<QCheckBox>(parent);
}

std::unique_ptr<QRadioButton> new_radio_button(QWidget *parent) {
    auto button = std::make_unique<QRadioButton>(parent);
    button->setAutoExclusive(false);
    return button;
}

void push_button_set_style(QPushButton &w, std::uint8_t style) {
    if (auto *btn = dynamic_cast<WinioPushButton *>(&w)) {
        btn->set_winio_style(style);
    }
}

void push_button_connect_clicked(QAbstractButton &w,
                                 callback_fn_t<void()> callback,
                                 std::uint8_t const *data) {
    QObject::connect(&w, &QAbstractButton::clicked,
                     [callback, data](bool) { callback(data); });
}

void button_set_icon(QAbstractButton &w, QImage const &icon) {
    w.setIcon(QIcon(QPixmap::fromImage(icon)));
}

void button_clear_icon(QAbstractButton &w) { w.setIcon(QIcon()); }
