use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{MainThreadMarker, NSDictionary, NSNumber, NSString};
use objc2_ui_kit::{
    UIApplication, UIFont, UIFontDescriptorSymbolicTraits, UIFontDescriptorTraitsAttribute,
    UIFontWeight, UIFontWeightBold, UIFontWeightLight, UIFontWeightMedium, UIFontWeightRegular,
    UIFontWeightSemibold, UIFontWeightTrait, UIUserInterfaceStyle, UIWindowScene,
};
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

// OK to use `keyWindow` because it is for application wide theme detection.
pub fn color_theme() -> crate::Result<ColorTheme> {
    let theme = first_ui_window_scene()?
        .map(|scene| {
            let trait_collection = scene.traitCollection();
            let style = unsafe { trait_collection.userInterfaceStyle() };
            match style {
                UIUserInterfaceStyle::Dark => ColorTheme::Dark,
                _ => ColorTheme::Light,
            }
        })
        .unwrap_or(ColorTheme::Light);
    Ok(theme)
}

pub(crate) fn first_ui_window_scene() -> crate::Result<Option<Retained<UIWindowScene>>> {
    let mtm = MainThreadMarker::new().ok_or(crate::Error::NotMainThread)?;
    crate::catch(|| {
        let app = UIApplication::sharedApplication(mtm);
        for scene in app.connectedScenes() {
            if let Ok(scene) = Retained::downcast::<UIWindowScene>(scene) {
                return Some(scene);
            }
        }
        None
    })
}

fn font_weight_to_uiweight(weight: FontWeight) -> UIFontWeight {
    unsafe {
        match weight {
            FontWeight::Light => UIFontWeightLight,
            FontWeight::Normal => UIFontWeightRegular,
            FontWeight::Medium => UIFontWeightMedium,
            FontWeight::SemiBold => UIFontWeightSemibold,
            FontWeight::Bold => UIFontWeightBold,
        }
    }
}

fn uiweight_to_font_weight(weight: f64) -> FontWeight {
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

/// Convert a [`UIFont`] to a [`Font`].
pub(crate) fn uifont_to_font(font: &UIFont) -> Font {
    unsafe {
        let desc = font.fontDescriptor();
        let traits = desc.symbolicTraits();
        let is_bold_trait = traits.contains(UIFontDescriptorSymbolicTraits::TraitBold);
        let weight = desc
            .objectForKey(UIFontDescriptorTraitsAttribute)
            .and_then(|obj| obj.downcast::<NSDictionary>().ok())
            .and_then(|dict| dict.objectForKey(UIFontWeightTrait))
            .and_then(|obj| obj.downcast::<NSNumber>().ok())
            .map(|num| uiweight_to_font_weight(num.doubleValue()))
            .unwrap_or(if is_bold_trait {
                FontWeight::Bold
            } else {
                FontWeight::Normal
            });
        Font {
            family: crate::from_nsstring(&font.familyName()),
            size: font.pointSize(),
            bold: is_bold_trait || weight.is_bold(),
            italic: traits.contains(UIFontDescriptorSymbolicTraits::TraitItalic),
            weight: Some(weight),
        }
    }
}

/// Convert a [`Font`] to a [`UIFont`].
pub(crate) fn font_to_uifont(font: &Font) -> Retained<UIFont> {
    unsafe {
        let weight = font.effective_weight();
        let ui_weight = font_weight_to_uiweight(weight);
        let base = if font.family.is_empty() {
            UIFont::systemFontOfSize_weight(font.size, ui_weight)
        } else {
            UIFont::fontWithName_size(&NSString::from_str(&font.family), font.size)
                .unwrap_or_else(|| UIFont::systemFontOfSize_weight(font.size, ui_weight))
        };
        let mut desc = base.fontDescriptor();
        if font.weight.is_some() {
            let weight_num = NSNumber::numberWithDouble(ui_weight);
            let traits_dict: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&[UIFontWeightTrait], &[weight_num.as_ref()]);
            let attrs: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(
                &[UIFontDescriptorTraitsAttribute],
                &[traits_dict.as_ref()],
            );
            desc = desc.fontDescriptorByAddingAttributes(&attrs);
            if font.italic {
                let traits = desc.symbolicTraits() | UIFontDescriptorSymbolicTraits::TraitItalic;
                desc = desc
                    .fontDescriptorWithSymbolicTraits(traits)
                    .unwrap_or(desc);
            }
        } else {
            let mut traits = UIFontDescriptorSymbolicTraits::empty();
            if weight.is_bold() {
                traits |= UIFontDescriptorSymbolicTraits::TraitBold;
            }
            if font.italic {
                traits |= UIFontDescriptorSymbolicTraits::TraitItalic;
            }
            desc = desc
                .fontDescriptorWithSymbolicTraits(traits)
                .unwrap_or(desc);
        }
        UIFont::fontWithDescriptor_size(&desc, font.size)
    }
}
