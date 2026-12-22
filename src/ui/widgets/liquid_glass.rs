use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::event::{self, Event};
use iced::mouse;
use iced::{
    Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
};

use crate::theme::colors::with_alpha;
use crate::theme::GlassPalette;

/// Understated, architectural iOS 26 / macOS glass panel widget:
/// - Pure flat translucent glass slab (zero gradients, zero outline gradients, zero neon glow)
/// - Crisp uniform 1px translucent hairline rim
/// - Soft, restrained elevation shadow
/// - Subtle hover lift in border luminosity (zero spotlight blobs)
pub struct LiquidGlass<'a, Message> {
    content: Element<'a, Message, Theme, Renderer>,
    palette: GlassPalette,
    radius: f32,
    padding: Padding,
    width: Length,
    height: Length,
    elevated: bool,
}

impl<'a, Message> LiquidGlass<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        palette: GlassPalette,
    ) -> Self {
        Self {
            content: content.into(),
            palette,
            radius: 16.0,
            padding: Padding::ZERO,
            width: Length::Fill,
            height: Length::Shrink,
            elevated: false,
        }
    }

    pub fn tint(self, _tint: Option<Color>) -> Self {
        // Keep glass slabs pure neutral translucent glass without colored edge tints
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn bezel(self, _bezel: f32) -> Self {
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn elevated(mut self, elevated: bool) -> Self {
        self.elevated = elevated;
        self
    }
}

impl<Message> Widget<Message, Theme, Renderer> for LiquidGlass<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let limits = limits.width(self.width).height(self.height);
        let pad_size = Size::new(self.padding.horizontal(), self.padding.vertical());
        let content_limits = limits.shrink(pad_size);

        let mut content =
            self.content
                .as_widget()
                .layout(&mut tree.children[0], renderer, &content_limits);
        content.move_to_mut(Point::new(self.padding.left, self.padding.top));

        let size = limits.resolve(self.width, self.height, content.size().expand(pad_size));

        layout::Node::with_children(size, vec![content])
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget().operate(
                &mut tree.children[0],
                child_layout,
                renderer,
                operation,
            );
        }
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget_mut().on_event(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            )
        } else {
            event::Status::Ignored
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget().mouse_interaction(
                &tree.children[0],
                child_layout,
                cursor,
                viewport,
                renderer,
            )
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, Renderer>> {
        let child_layout = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout,
            renderer,
            translation,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 2.0 || bounds.height < 2.0 {
            return;
        }

        let effective_radius = self.radius.min(bounds.width * 0.5).min(bounds.height * 0.5);
        let hovered = cursor.is_over(bounds);

        let base_surface = if self.elevated {
            self.palette.glass_elevated
        } else {
            self.palette.glass_surface
        };
        let fill_alpha = if self.elevated {
            self.palette.surface_alpha(self.palette.elevated_fill_alpha)
        } else {
            self.palette.surface_alpha(self.palette.card_fill_alpha)
        };

        // Crisp uniform 1px translucent hairline glass border (subtle lift on hover)
        let border_alpha = self.palette.border_alpha(if hovered { 0.22 } else { 0.14 });

        <Renderer as iced::advanced::Renderer>::fill_quad(
            renderer,
            Quad {
                bounds,
                border: Border {
                    color: with_alpha(self.palette.glass_border, border_alpha),
                    width: 1.0,
                    radius: effective_radius.into(),
                },
                shadow: Shadow {
                    color: with_alpha(
                        self.palette.glass_shadow,
                        if self.palette.transparent { 0.24 } else { 0.34 },
                    ),
                    offset: Vector::new(0.0, if self.elevated { 4.0 } else { 6.0 }),
                    blur_radius: if self.elevated { 12.0 } else { 18.0 },
                },
            },
            Background::Color(with_alpha(base_surface, fill_alpha)),
        );

        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }
}

impl<'a, Message: 'a> From<LiquidGlass<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(glass: LiquidGlass<'a, Message>) -> Self {
        Element::new(glass)
    }
}

pub fn liquid_glass<'a, Message: 'a>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    palette: GlassPalette,
) -> LiquidGlass<'a, Message> {
    LiquidGlass::new(content, palette)
}
