#include "list_box.hpp"
#include <QApplication>
#include <QColor>
#include <QFont>
#include <QFontMetrics>
#include <QIcon>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QStyle>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <algorithm>
#include <cmath>

namespace {

constexpr int kRoleIsRich = Qt::UserRole + 100;
constexpr int kRoleSubtitle = Qt::UserRole + 101;
constexpr int kRoleBadge = Qt::UserRole + 102;
constexpr int kRoleBadgeColor = Qt::UserRole + 103;
constexpr int kRoleTextColor = Qt::UserRole + 104;
constexpr int kRoleHasMeter = Qt::UserRole + 105;
constexpr int kRoleMeterFraction = Qt::UserRole + 106;
constexpr int kRoleMeterColor = Qt::UserRole + 107;
constexpr int kRoleIsSectionHeader = Qt::UserRole + 108;
constexpr int kRoleCustomHeight = Qt::UserRole + 109;

QFont scaled_smaller_font(QFont const &base, double delta_pt) {
    QFont f = base;
    if (f.pointSizeF() > 0.0) {
        f.setPointSizeF(std::max(8.0, f.pointSizeF() - delta_pt));
    } else if (f.pixelSize() > 0) {
        f.setPixelSize(
            std::max(10, f.pixelSize() - static_cast<int>(delta_pt + 0.5)));
    }
    return f;
}

class WinioListItemDelegate final : public QStyledItemDelegate {
  public:
    using QStyledItemDelegate::QStyledItemDelegate;

    QSize sizeHint(QStyleOptionViewItem const &option,
                   QModelIndex const &index) const override {
        if (!index.data(kRoleIsRich).toBool()) {
            return QStyledItemDelegate::sizeHint(option, index);
        }
        const int w = option.rect.width() > 0 ? option.rect.width() : 200;
        const double custom_h = index.data(kRoleCustomHeight).toDouble();
        if (std::isfinite(custom_h) && custom_h > 0.0) {
            return QSize(w, static_cast<int>(std::min(custom_h, 10000.0)));
        }
        if (index.data(kRoleIsSectionHeader).toBool()) {
            QFont hf = scaled_smaller_font(option.font, 1.5);
            hf.setWeight(QFont::DemiBold);
            QFontMetrics hfm(hf);
            const int pad = index.row() == 0 ? 8 : 16;
            const int min_h = index.row() == 0 ? 24 : 32;
            return QSize(w, std::max(min_h, hfm.height() + pad));
        }
        const bool has_sub = !index.data(kRoleSubtitle).toString().isEmpty();
        const bool has_meter = index.data(kRoleHasMeter).toBool();
        QFont title_font = option.font;
        title_font.setWeight(QFont::Medium);
        const int title_h = QFontMetrics(title_font).height();
        if (has_sub || has_meter) {
            const int sub_h =
                std::max(14, QFontMetrics(scaled_smaller_font(option.font, 1.5))
                                 .height());
            return QSize(w, std::max(50, title_h + sub_h + 18));
        }
        return QSize(w, std::max(32, title_h + 12));
    }

    void paint(QPainter *painter, QStyleOptionViewItem const &option,
               QModelIndex const &index) const override {
        if (!index.data(kRoleIsRich).toBool()) {
            QStyledItemDelegate::paint(painter, option, index);
            return;
        }

        painter->save();
        painter->setRenderHint(QPainter::Antialiasing, true);

        QStyleOptionViewItem opt = option;
        initStyleOption(&opt, index);
        const QRect r = opt.rect;
        const bool is_header = index.data(kRoleIsSectionHeader).toBool();

        if (is_header) {
            if (index.row() > 0) {
                QColor sep = opt.palette.color(QPalette::WindowText);
                sep.setAlpha(28);
                painter->setPen(QPen(sep, 1.0));
                painter->drawLine(r.left() + 8, r.top() + 5, r.right() - 8,
                                  r.top() + 5);
            }
            QFont hf = scaled_smaller_font(opt.font, 1.5);
            hf.setWeight(QFont::DemiBold);
            hf.setLetterSpacing(QFont::AbsoluteSpacing, 0.8);
            painter->setFont(hf);
            QColor hc = opt.palette.color(QPalette::WindowText);
            hc.setAlpha(135);
            painter->setPen(hc);
            const QString label =
                index.data(Qt::DisplayRole).toString().toUpper();
            const int text_y = index.row() == 0 ? r.top() + 4 : r.top() + 11;
            const int avail_w = std::max(0, r.width() - 20);
            const QRect hr(r.left() + 10, text_y, avail_w,
                           std::max(0, r.bottom() - text_y));
            const QString elided =
                QFontMetrics(hf).elidedText(label, Qt::ElideRight, avail_w);
            painter->drawText(hr, Qt::AlignLeft | Qt::AlignVCenter, elided);
            painter->restore();
            return;
        }

        // Draw native KDE/Qt hover & selection highlight without text.
        opt.text.clear();
        opt.icon = QIcon();
        QStyle const *style =
            opt.widget ? opt.widget->style() : QApplication::style();
        style->drawPrimitive(QStyle::PE_PanelItemViewItem, &opt, painter,
                             opt.widget);

        const bool selected = opt.state & QStyle::State_Selected;
        QColor fg = selected ? opt.palette.color(QPalette::HighlightedText)
                             : opt.palette.color(QPalette::Text);
        if (!selected) {
            const QVariant tc = index.data(kRoleTextColor);
            if (tc.canConvert<QColor>() && tc.value<QColor>().isValid()) {
                fg = tc.value<QColor>();
            }
        }
        QColor muted = fg;
        muted.setAlpha(selected ? 210 : 155);

        const QString badge = index.data(kRoleBadge).toString();
        const QString title = index.data(Qt::DisplayRole).toString();
        const QString subtitle = index.data(kRoleSubtitle).toString();
        const bool has_meter = index.data(kRoleHasMeter).toBool();

        const int pad_x = 10;
        int x = r.left() + pad_x;
        const int right_limit = r.right() - pad_x;

        QFont title_font = opt.font;
        title_font.setWeight(QFont::Medium);
        QFontMetrics title_fm(title_font);

        const bool two_line = !subtitle.isEmpty() || has_meter;
        const int line1_h = title_fm.height();
        const int line1_y =
            two_line ? (r.top() + 7) : (r.top() + (r.height() - line1_h) / 2);

        if (!badge.isEmpty()) {
            QColor bc = fg;
            if (!selected) {
                const QVariant bcv = index.data(kRoleBadgeColor);
                if (bcv.canConvert<QColor>() && bcv.value<QColor>().isValid()) {
                    bc = bcv.value<QColor>();
                }
            }
            painter->setFont(opt.font);
            painter->setPen(bc);
            const QFontMetrics badge_fm(opt.font);
            const int badge_w =
                std::max(20, badge_fm.boundingRect(badge).width() + 4);
            const int clamped_badge_w =
                std::min(badge_w, std::max(0, right_limit - x));
            painter->drawText(QRect(x, line1_y, clamped_badge_w, line1_h),
                              Qt::AlignHCenter | Qt::AlignVCenter, badge);
            x += clamped_badge_w + 4;
        }

        painter->setFont(title_font);
        painter->setPen(fg);
        const int title_w = std::max(0, right_limit - x);
        const QString elided_title =
            title_fm.elidedText(title, Qt::ElideRight, title_w);
        painter->drawText(QRect(x, line1_y, title_w, line1_h),
                          Qt::AlignLeft | Qt::AlignVCenter, elided_title);

        if (two_line) {
            QFont sub_font = scaled_smaller_font(opt.font, 1.5);
            QFontMetrics sub_fm(sub_font);
            const int line2_y = line1_y + line1_h + 4;
            const int line2_h = std::max(14, sub_fm.height());
            int sx = r.left() + pad_x;

            if (has_meter) {
                const int bar_w = std::min(48, std::max(0, right_limit - sx));
                const int bar_h = 4;
                const int bar_y = line2_y + (line2_h - bar_h) / 2;
                if (bar_w > 0) {
                    QColor track = fg;
                    track.setAlpha(45);
                    painter->setPen(Qt::NoPen);
                    painter->setBrush(track);
                    painter->drawRoundedRect(QRectF(sx, bar_y, bar_w, bar_h),
                                             2.0, 2.0);

                    const double raw_frac =
                        index.data(kRoleMeterFraction).toDouble();
                    const double frac = std::isfinite(raw_frac)
                                            ? std::clamp(raw_frac, 0.0, 1.0)
                                            : 0.0;
                    QColor fill = index.data(kRoleMeterColor).value<QColor>();
                    if (!fill.isValid()) {
                        fill = opt.palette.color(QPalette::Highlight);
                    }
                    const double fw =
                        std::max(frac > 0.0 ? 3.0 : 0.0, bar_w * frac);
                    if (fw > 0.0) {
                        painter->setBrush(fill);
                        painter->drawRoundedRect(
                            QRectF(sx, bar_y, std::min<double>(fw, bar_w),
                                   bar_h),
                            2.0, 2.0);
                    }
                    sx += bar_w + 8;
                }
            }

            if (!subtitle.isEmpty()) {
                painter->setFont(sub_font);
                painter->setPen(muted);
                const int sub_w = std::max(0, right_limit - sx);
                const QString elided_sub =
                    sub_fm.elidedText(subtitle, Qt::ElideRight, sub_w);
                painter->drawText(QRect(sx, line2_y, sub_w, line2_h),
                                  Qt::AlignLeft | Qt::AlignVCenter, elided_sub);
            }
        }

        painter->restore();
    }
};

} // namespace

std::unique_ptr<QListWidget> new_list_widget(QWidget *parent) {
    auto list = std::make_unique<QListWidget>(parent);
    list->setSelectionMode(QAbstractItemView::SingleSelection);
    list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    list->setItemDelegate(new WinioListItemDelegate(list.get()));
    return list;
}

void list_widget_connect_select(QListWidget &w, callback_fn_t<void()> callback,
                                std::uint8_t const *data) {
    QObject::connect(&w, &QListWidget::itemSelectionChanged,
                     [callback, data]() { callback(data); });
}

void list_widget_set_plain_item(QListWidget &w, int i, QString const &text) {
    QListWidgetItem *item = w.item(i);
    if (!item) {
        return;
    }
    item->setText(text);
    item->setData(kRoleIsRich, false);
    item->setData(kRoleSubtitle, QVariant());
    item->setData(kRoleBadge, QVariant());
    item->setData(kRoleBadgeColor, QVariant());
    item->setData(kRoleTextColor, QVariant());
    item->setData(kRoleHasMeter, false);
    item->setData(kRoleMeterFraction, QVariant());
    item->setData(kRoleMeterColor, QVariant());
    item->setData(kRoleIsSectionHeader, false);
    item->setData(kRoleCustomHeight, QVariant());
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
}

bool list_widget_set_selected(QListWidget &w, int i, bool selected) {
    QListWidgetItem *item = w.item(i);
    if (!item) {
        return false;
    }
    if (selected && !(item->flags() & Qt::ItemIsSelectable)) {
        return true;
    }
    item->setSelected(selected);
    return true;
}

void list_widget_set_rich_item(
    QListWidget &w, int i, bool insert_new, QString const &text,
    bool has_subtitle, QString const &subtitle, bool has_badge,
    QString const &badge, bool has_badge_color, std::uint8_t badge_r,
    std::uint8_t badge_g, std::uint8_t badge_b, std::uint8_t badge_a,
    bool has_text_color, std::uint8_t text_r, std::uint8_t text_g,
    std::uint8_t text_b, std::uint8_t text_a, bool has_meter,
    double meter_fraction, std::uint8_t meter_r, std::uint8_t meter_g,
    std::uint8_t meter_b, std::uint8_t meter_a, bool is_section_header,
    bool selectable, double custom_height) {
    QListWidgetItem *item = nullptr;
    if (insert_new) {
        const int idx = std::clamp(i, 0, w.count());
        item = new QListWidgetItem(text);
        w.insertItem(idx, item);
    } else {
        item = w.item(i);
        if (!item) {
            return;
        }
        item->setText(text);
    }
    const double safe_frac = std::isfinite(meter_fraction)
                                 ? std::clamp(meter_fraction, 0.0, 1.0)
                                 : 0.0;
    const double safe_height =
        (std::isfinite(custom_height) && custom_height > 0.0)
            ? std::min(custom_height, 10000.0)
            : 0.0;
    item->setData(kRoleIsRich, true);
    item->setData(kRoleSubtitle, has_subtitle ? subtitle : QString());
    item->setData(kRoleBadge, has_badge ? badge : QString());
    if (has_badge_color) {
        item->setData(kRoleBadgeColor,
                      QColor(badge_r, badge_g, badge_b, badge_a));
    } else {
        item->setData(kRoleBadgeColor, QVariant());
    }
    if (has_text_color) {
        item->setData(kRoleTextColor, QColor(text_r, text_g, text_b, text_a));
    } else {
        item->setData(kRoleTextColor, QVariant());
    }
    item->setData(kRoleHasMeter, has_meter);
    item->setData(kRoleMeterFraction, safe_frac);
    item->setData(kRoleMeterColor,
                  has_meter ? QVariant(QColor(meter_r, meter_g, meter_b, meter_a))
                            : QVariant());
    item->setData(kRoleIsSectionHeader, is_section_header);
    item->setData(kRoleCustomHeight, safe_height);
    if (is_section_header || !selectable) {
        item->setSelected(false);
        item->setFlags(Qt::NoItemFlags);
    } else {
        item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
    }
}
