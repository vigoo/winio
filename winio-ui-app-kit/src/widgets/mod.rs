use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSFont, NSFontDescriptorSymbolicTraits, NSFontTraitsAttribute, NSFontWeight, NSFontWeightBold,
    NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold,
    NSFontWeightTrait,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};
use winio_primitive::{ColorTheme, Font, FontWeight};

mod canvas;
pub use canvas::*;

mod window;
pub use window::*;

mod dialog;
pub use dialog::*;

mod popover;
pub use popover::*;

mod drop_area;
pub use drop_area::*;

mod button;
pub use button::*;

mod menu_button;
pub use menu_button::*;

mod edit;
pub use edit::*;

mod text_box;
pub use text_box::*;

mod label;
pub use label::*;

mod picture;
pub use picture::*;

mod progress;
pub use progress::*;

mod combo_box;
pub use combo_box::*;

mod list_box;
pub use list_box::*;

mod tree_view;
pub use tree_view::*;

mod scroll_bar;
pub use scroll_bar::*;

mod scroll_view;
pub use scroll_view::*;

mod splitter;
pub use splitter::*;

mod slider;
pub use slider::*;

#[cfg(feature = "media")]
mod media;
#[cfg(feature = "media")]
pub use media::*;

#[cfg(feature = "webview")]
mod webview;
#[cfg(feature = "webview")]
pub use webview::*;

mod tab_view;
pub use tab_view::*;

mod group_box;
pub use group_box::*;

mod up_down_edit;
pub use up_down_edit::*;

#[cfg(feature = "wgpu")]
mod wgpu;
#[cfg(feature = "wgpu")]
pub use wgpu::*;

pub fn color_theme() -> crate::Result<ColorTheme> {
    crate::catch(|| {
        let osx_mode =
            NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
        let is_dark = osx_mode
            .map(|mode| mode.isEqualToString(ns_string!("Dark")))
            .unwrap_or_default();
        if is_dark {
            ColorTheme::Dark
        } else {
            ColorTheme::Light
        }
    })
}

fn font_weight_to_nsweight(weight: FontWeight) -> NSFontWeight {
    unsafe {
        match weight {
            FontWeight::Light => NSFontWeightLight,
            FontWeight::Normal => NSFontWeightRegular,
            FontWeight::Medium => NSFontWeightMedium,
            FontWeight::SemiBold => NSFontWeightSemibold,
            FontWeight::Bold => NSFontWeightBold,
        }
    }
}

fn nsweight_to_font_weight(weight: f64) -> FontWeight {
    if weight < -0.2 {
        FontWeight::Light
    } else if weight < 0.12 {
        FontWeight::Normal
    } else if weight < 0.26 {
        FontWeight::Medium
    } else if weight < 0.35 {
        FontWeight::SemiBold
    } else {
        FontWeight::Bold
    }
}

/// Convert an [`NSFont`] to a [`Font`].
pub(crate) fn nsfont_to_font(font: &NSFont) -> Font {
    let desc = font.fontDescriptor();
    let traits = desc.symbolicTraits();
    let is_bold_trait = traits.contains(NSFontDescriptorSymbolicTraits::TraitBold);
    let weight = unsafe {
        desc.objectForKey(NSFontTraitsAttribute)
            .and_then(|obj| obj.downcast::<NSDictionary>().ok())
            .and_then(|dict| dict.objectForKey(NSFontWeightTrait))
            .and_then(|obj| obj.downcast::<NSNumber>().ok())
            .map(|num| nsweight_to_font_weight(num.doubleValue()))
    }
    .unwrap_or(if is_bold_trait {
        FontWeight::Bold
    } else {
        FontWeight::Normal
    });
    Font {
        family: font
            .familyName()
            .map(|s| crate::from_nsstring(&s))
            .unwrap_or_default(),
        size: font.pointSize(),
        bold: is_bold_trait || weight.is_bold(),
        italic: traits.contains(NSFontDescriptorSymbolicTraits::TraitItalic),
        weight: Some(weight),
    }
}

/// Convert a [`Font`] to an [`NSFont`].
pub(crate) fn font_to_nsfont(font: &Font) -> Retained<NSFont> {
    let weight = font.effective_weight();
    let ns_weight = font_weight_to_nsweight(weight);
    let base = if font.family.is_empty() {
        NSFont::systemFontOfSize_weight(font.size, ns_weight)
    } else {
        NSFont::fontWithName_size(&NSString::from_str(&font.family), font.size)
            .unwrap_or_else(|| NSFont::systemFontOfSize_weight(font.size, ns_weight))
    };
    let mut desc = base.fontDescriptor();
    if font.weight.is_some() {
        unsafe {
            let weight_num = NSNumber::numberWithDouble(ns_weight);
            let traits_dict: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&[NSFontWeightTrait], &[weight_num.as_ref()]);
            let attrs: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&[NSFontTraitsAttribute], &[traits_dict.as_ref()]);
            desc = desc.fontDescriptorByAddingAttributes(&attrs);
        }
        if font.italic {
            let traits = desc.symbolicTraits() | NSFontDescriptorSymbolicTraits::TraitItalic;
            desc = desc.fontDescriptorWithSymbolicTraits(traits);
        }
    } else {
        let mut traits = NSFontDescriptorSymbolicTraits::empty();
        if weight.is_bold() {
            traits |= NSFontDescriptorSymbolicTraits::TraitBold;
        }
        if font.italic {
            traits |= NSFontDescriptorSymbolicTraits::TraitItalic;
        }
        desc = desc.fontDescriptorWithSymbolicTraits(traits);
    }
    NSFont::fontWithDescriptor_size(&desc, font.size).unwrap_or(base)
}
