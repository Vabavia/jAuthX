// Native AppKit front end. Rust owns the live profile and the editor draft.
// Only the main thread calls profile APIs. macOS authorization runs separately.
#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <QuartzCore/QuartzCore.h>
#import <math.h>
#import "mac.h"

static NSColor *rgb(unsigned c) {
    return [NSColor colorWithSRGBRed:(c >> 16) / 255.0 green:((c >> 8) & 255) / 255.0
                               blue:(c & 255) / 255.0 alpha:1];
}

static NSData *asset(int index) {
    size_t length = 0;
    const unsigned char *bytes = jx_asset(index, &length);
    return [NSData dataWithBytesNoCopy:(void *)bytes length:length freeWhenDone:NO];
}

static NSFont *mono(CGFloat height) {
    return [NSFont fontWithName:@"Menlo-Bold" size:height] ?:
           [NSFont monospacedSystemFontOfSize:height weight:NSFontWeightBold];
}

static void text(NSString *s, NSRect rect, NSFont *font, NSColor *color, NSTextAlignment alignment) {
    NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
    style.lineBreakMode = NSLineBreakByTruncatingTail;
    style.alignment = alignment;
    NSDictionary *attrs = @{ NSFontAttributeName:font, NSForegroundColorAttributeName:color,
                             NSParagraphStyleAttributeName:style };
    CGFloat h = [s sizeWithAttributes:attrs].height;
    rect.origin.y += (rect.size.height - h) / 2;
    rect.size.height = ceil(h);
    [s drawInRect:rect withAttributes:attrs];
}

static NSButton *button(NSView *view, NSString *title, id target, SEL action) {
    NSButton *b = [NSButton buttonWithTitle:title target:target action:action];
    [view addSubview:b];
    return b;
}

static NSTextField *label(NSView *view, NSString *s) {
    NSTextField *field = [NSTextField labelWithString:s];
    field.lineBreakMode = NSLineBreakByTruncatingTail;
    [view addSubview:field];
    return field;
}

// Use private glyph outlines; do not install a system font. Position by the
// reference ink bounds, so a three-digit group starting with 1 never shifts.
@interface JXLCD : NSObject
- (void)paint:(NSString *)s sample:(NSString *)sample in:(NSRect)rect color:(NSColor *)color;
@end

@implementation JXLCD {
    CGPathRef _glyphs[128];
    CGFloat _advances[128];
}
- (instancetype)init {
    if ((self = [super init])) {
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)asset(1));
        CGFontRef raw = CGFontCreateWithDataProvider(provider);
        CGDataProviderRelease(provider);
        CTFontRef font = CTFontCreateWithGraphicsFont(raw, 100, NULL, NULL);
        CGFontRelease(raw);
        for (UniChar c = 32; c < 127; c++) {
            CGGlyph glyph;
            if (CTFontGetGlyphsForCharacters(font, &c, &glyph, 1)) {
                _glyphs[c] = CTFontCreatePathForGlyph(font, glyph, NULL);
                _advances[c] = CTFontGetAdvancesForGlyphs(font, kCTFontOrientationHorizontal, &glyph, NULL, 1);
            }
        }
        CFRelease(font);
    }
    return self;
}
- (void)dealloc {
    for (int i = 0; i < 128; i++) if (_glyphs[i]) CGPathRelease(_glyphs[i]);
}
- (void)paint:(NSString *)s sample:(NSString *)sample in:(NSRect)rect color:(NSColor *)color {
    CGRect bounds = CGRectNull;
    CGFloat x = 0;
    for (NSUInteger i = 0; i < sample.length; i++) {
        unichar c = [sample characterAtIndex:i];
        if (c >= 128) continue;
        if (_glyphs[c]) {
            CGRect box = CGPathGetPathBoundingBox(_glyphs[c]);
            if (!CGRectIsEmpty(box)) bounds = CGRectUnion(bounds, CGRectOffset(box, x, 0));
        }
        x += _advances[c];
    }
    if (CGRectIsEmpty(bounds)) return;
    CGContextRef g = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(g);
    CGContextTranslateCTM(g, NSMinX(rect), NSMinY(rect));
    CGContextScaleCTM(g, NSWidth(rect) / CGRectGetWidth(bounds), -NSHeight(rect) / CGRectGetHeight(bounds));
    CGContextTranslateCTM(g, -CGRectGetMinX(bounds), -CGRectGetMaxY(bounds));
    CGContextSetFillColorWithColor(g, color.CGColor);
    for (NSUInteger i = 0; i < s.length; i++) {
        unichar c = [s characterAtIndex:i];
        if (c >= 128) continue;
        if (_glyphs[c]) CGContextAddPath(g, _glyphs[c]);
        CGContextTranslateCTM(g, _advances[c], 0);
    }
    CGContextFillPath(g);
    CGContextRestoreGState(g);
}
@end

static void mark(CGFloat x, NSColor *color) {
    NSBezierPath *asterisk = [NSBezierPath bezierPath];
    asterisk.lineWidth = 120. / 85.;
    for (int i = 0; i < 3; i++) {
        CGFloat a = M_PI * i / 3;
        [asterisk moveToPoint:NSMakePoint(x - sin(a) * 5, 75 - cos(a) * 5)];
        [asterisk lineToPoint:NSMakePoint(x + sin(a) * 5, 75 + cos(a) * 5)];
    }
    [color setStroke];
    [asterisk stroke];
}

@interface JXFlipped : NSView
@end
@implementation JXFlipped
- (BOOL)isFlipped { return YES; }
@end

@interface JXBackground : JXFlipped
@end
@implementation JXBackground
- (void)drawRect:(NSRect)rect {
    [NSColor.windowBackgroundColor setFill];
    NSRectFill(rect);
}
@end

@interface JXWindow : NSWindow
@end
@implementation JXWindow
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return YES; }
@end

// The compact login has no visible Cancel button to handle Escape.
@interface JXUnlockWindow : NSWindow
@end
@implementation JXUnlockWindow
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    if ([event.charactersIgnoringModifiers isEqualToString:@"\e"]) {
        [self performClose:nil];
        return YES;
    }
    return [super performKeyEquivalent:event];
}
@end

@interface JXSurface : JXFlipped
@end

@implementation JXSurface
- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) {
        self.wantsLayer = YES;
        self.layerContentsRedrawPolicy = NSViewLayerContentsRedrawOnSetNeedsDisplay;
    }
    return self;
}
- (void)paintContent:(NSRect)dirty {}
- (BOOL)wantsUpdateLayer { return YES; }
- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    self.needsDisplay = YES;
}

// Publish the finished frame directly. Drawing even a cached image through
// AppKit's window context on each timer tick can trigger large GPU allocations.
- (void)updateLayer {
    NSSize points = self.bounds.size;
    if (points.width <= 0 || points.height <= 0) return;
    CGFloat scale = self.window.backingScaleFactor ?: 1;
    size_t w = MAX(1L, lround(points.width * scale));
    size_t h = MAX(1L, lround(points.height * scale));
    // Use the same destination profile as AppKit's window drawing context.
    NSColorSpace *space = self.window.colorSpace;
    if (!space || space.colorSpaceModel != NSColorSpaceModelRGB) space = NSColorSpace.sRGBColorSpace;
    CGContextRef bitmap = CGBitmapContextCreate(NULL, w, h, 8, 0, space.CGColorSpace,
            kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
    if (!bitmap) { self.layer.contents = nil; return; }

    // Match JXFlipped's top-left origin in points, including on Retina.
    CGContextTranslateCTM(bitmap, 0, h);
    CGContextScaleCTM(bitmap, w / points.width, -((CGFloat)h) / points.height);
    CGContextTranslateCTM(bitmap, -NSMinX(self.bounds), -NSMinY(self.bounds));
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:bitmap flipped:YES];
    [self paintContent:self.bounds];
    [NSGraphicsContext restoreGraphicsState];
    CGImageRef frame = CGBitmapContextCreateImage(bitmap);
    CGContextRelease(bitmap);
    if (!frame) { self.layer.contents = nil; return; }

    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.layer.contentsScale = scale;
    self.layer.contents = (__bridge id)frame;
    [CATransaction commit];
    CGImageRelease(frame);
}
- (void)drawRect:(NSRect)dirty {
    // A non-screen context (printing or cacheDisplay) can still request a draw.
    [self paintContent:dirty];
}
@end

@class JXController;
@interface JXTracked : JXSurface
@property(nonatomic,weak) JXController *owner;
@property(nonatomic) NSInteger hover;
- (NSInteger)actionAt:(NSPoint)p;
@end

@implementation JXTracked {
    NSTrackingArea *_tracking;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_tracking) [self removeTrackingArea:_tracking];
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited | NSTrackingMouseMoved |
                NSTrackingActiveAlways | NSTrackingInVisibleRect
        owner:self userInfo:nil];
    [self addTrackingArea:_tracking];
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (NSInteger)actionAt:(NSPoint)p { return 0; }
// AppKit owns the pointer through resetCursorRects. Mouse tracking only
// updates the artwork, so it cannot race the system cursor during a move.
- (void)mouseMoved:(NSEvent *)event {
    NSInteger item = [self actionAt:[self convertPoint:event.locationInWindow fromView:nil]];
    if (item != self.hover) {
        self.hover = item;
        self.needsDisplay = YES;
    }
}
- (void)mouseEntered:(NSEvent *)event { [self mouseMoved:event]; }
- (void)mouseExited:(NSEvent *)event {
    self.hover = 0;
    self.needsDisplay = YES;
}
@end


static NSString *str(const char *p) {
    return p ? [NSString stringWithUTF8String:p] : @"";
}

@interface JXPanel : JXTracked
@property(nonatomic,strong) JXLCD *lcd;
@property(nonatomic,strong) NSImage *art;
@property(nonatomic) BOOL menuVisible;
- (void)toggleZoom;
@end

// A two-second tick only changes a thin strip. Keep its bitmap independent
// of the panel so the digits and all the labels can stay on screen.
@interface JXTimerStrip : JXSurface
@property(nonatomic,strong) JXPanel *panel;
@end

@implementation JXTimerStrip
- (NSView *)hitTest:(NSPoint)point { return nil; }
- (void)paintContent:(NSRect)dirty {
    CGContextRef g = NSGraphicsContext.currentContext.CGContext;
    CGContextClearRect(g, self.bounds);
    CGContextSaveGState(g);
    CGContextTranslateCTM(g, -NSMinX(self.frame), -NSMinY(self.frame));
    CGContextScaleCTM(g, NSWidth(self.panel.bounds) / 350., NSHeight(self.panel.bounds) / 120.);
    int seconds = (int)(time(NULL) % 30);
    NSString *bars = @"---------------";
    [self.panel.lcd paint:[bars substringToIndex:15 - seconds / 2] sample:bars
                 in:NSMakeRect(37, 91, 264, 3) color:rgb(0)];
    CGContextRestoreGState(g);
}
@end

@interface JXList : JXTracked
@end

typedef NS_ENUM(NSInteger, JXPrompt) { Login, Setup, Change, ImportFile, ExportFile, FilePIN };

@interface JXController : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property(nonatomic,strong) JXWindow *display;
@property(nonatomic,copy) NSString *displayPositionKey;
@property(nonatomic) BOOL resizingDisplay;
@property(nonatomic,strong) JXPanel *panel;
@property(nonatomic,strong) JXTimerStrip *strip;
@property(nonatomic,strong) NSScrollView *scroll;
@property(nonatomic,strong) JXList *list;
@property(nonatomic) int selected, copied, zoom;
@property(nonatomic) BOOL next, expanded, authenticating;
@property(nonatomic,strong) NSTimer *timer, *feedback;
@property(nonatomic) long long period;
@property(nonatomic,copy) NSString *failure;
@property(nonatomic,strong) NSWindow *editor, *prompt;
@property(nonatomic,strong) NSTextField *first, *repeat, *errorLabel, *message;
@property(nonatomic,strong) NSButton *pinButton, *addButton, *keychainButton;
@property(nonatomic,strong) NSButton *saveButton, *cancelButton;
@property(nonatomic,strong) NSArray<NSButton *> *actions;
@property(nonatomic,strong) NSScrollView *editorScroll;
@property(nonatomic,strong) NSArray<NSTextField *> *headers;
@property(nonatomic,strong) NSMutableArray<NSArray<NSTextField *> *> *rows;
@property(nonatomic,strong) NSMutableArray<NSButton *> *deletes;
@property(nonatomic) JXPrompt mode;
@property(nonatomic,strong) NSURL *transfer;
- (void)resizeDisplay;
- (void)copyRow:(int)row next:(BOOL)next;
- (void)selectRow:(int)row;
- (void)edit;
- (BOOL)pasteQR:(BOOL)explicit;
@end

typedef NS_ENUM(NSInteger, JXAction) {
    Move, CycleBack, Cycle, Minimize, Close, Expand, Edit, CopyCode, Preview, Resize, DismissZoom, ZoomFirst
};

// The cutouts in the 350 × 120 artwork define both the label and hit bounds.
static const NSRect previousRect = {{204, 0}, {32, 19}};
static const NSRect nextRect = {{240, 0}, {32, 19}};
static const NSRect minimizeRect = {{288, 0}, {28, 19}};
static const NSRect closeRect = {{320, 0}, {28, 19}};
static const NSRect expandRect = {{14, 101}, {72, 19}};
static const NSRect editRect = {{242, 101}, {52, 19}};
static const NSRect resizeRect = {{330, 101}, {20, 19}};
static const NSRect copyNextRect = {{251, 25}, {79, 60}};
static const NSRect zoomRect = {{15, 35}, {320, 46}};

@implementation JXPanel {
    NSPoint _dragOrigin;
    int _startZoom;
}
- (void)resetCursorRects {
    [super resetCursorRects];
    const NSRect controls[] = {previousRect, nextRect, minimizeRect, closeRect,
                               expandRect, editRect, resizeRect, copyNextRect};
    CGFloat sx = NSWidth(self.bounds) / 350., sy = NSHeight(self.bounds) / 120.;
    if (sx <= 0 || sy <= 0) return;
    size_t count = self.menuVisible ? 1 : sizeof(controls) / sizeof(controls[0]);
    for (size_t i = 0; i < count; ++i) {
        NSRect r = self.menuVisible ? zoomRect : controls[i];
        NSRect area = NSMakeRect(NSMinX(r) * sx, NSMinY(r) * sy, NSWidth(r) * sx, NSHeight(r) * sy);
        [self addCursorRect:area cursor:NSCursor.pointingHandCursor];
    }
}
- (void)setMenuVisible:(BOOL)visible {
    _menuVisible = visible;
    [self.window invalidateCursorRectsForView:self];
}
- (NSInteger)actionAt:(NSPoint)p {
    p.x *= 350 / NSWidth(self.bounds);
    p.y *= 120 / NSHeight(self.bounds);
    if (self.menuVisible)
        return CGRectContainsPoint(zoomRect, p)
            ? ZoomFirst + (NSInteger)((p.x - NSMinX(zoomRect)) / 64) : DismissZoom;
    if (CGRectContainsPoint(previousRect, p)) return CycleBack;
    if (CGRectContainsPoint(nextRect, p)) return Cycle;
    if (CGRectContainsPoint(minimizeRect, p)) return Minimize;
    if (CGRectContainsPoint(closeRect, p)) return Close;
    if (CGRectContainsPoint(expandRect, p)) return Expand;
    if (CGRectContainsPoint(editRect, p)) return Edit;
    if (CGRectContainsPoint(resizeRect, p)) return Resize;
    if (CGRectContainsPoint(copyNextRect, p))
        return p.y < NSMidY(copyNextRect) ? CopyCode : Preview;
    return Move;
}
- (void)mouseDown:(NSEvent *)event {
    JXController *owner = self.owner;
    if (event.modifierFlags & NSEventModifierFlagControl) { [self rightMouseDown:event]; return; }
    NSInteger action = [self actionAt:[self convertPoint:event.locationInWindow fromView:nil]];
    if (self.menuVisible) {
        self.menuVisible = NO;
        self.hover = 0;
        if (action >= ZoomFirst && action < ZoomFirst + 5) {
            owner.zoom = 100 + 25 * (int)(action - ZoomFirst);
            [owner resizeDisplay];
            jx_set_zoom(owner.zoom);
        }
        self.needsDisplay = YES;
        return;
    }
    switch (action) {
        case CycleBack: case Cycle: {
            int count = jx_count();
            if (count > 0) {
                int step = action == CycleBack ? count - 1 : 1;
                [owner selectRow:(owner.selected + step) % count];
            }
            break;
        }
        // Like Command-H, use the existing app icon without a separate Dock tile.
        case Minimize: [NSApp hide:self]; break;
        case Close: [NSApp terminate:nil]; break;
        case CopyCode: [owner copyRow:owner.selected next:owner.next]; break;
        case Preview: owner.next = !owner.next; self.needsDisplay = YES; break;
        case Expand: owner.expanded = !owner.expanded; [owner resizeDisplay]; break;
        case Edit: [owner edit]; break;
        case Resize: _dragOrigin = NSEvent.mouseLocation; _startZoom = owner.zoom; break;
        default: [self.window performWindowDragWithEvent:event]; break;
    }
}
- (void)mouseDragged:(NSEvent *)event {
    if (!_startZoom) return;
    NSPoint now = NSEvent.mouseLocation;
    CGFloat dx = now.x - _dragOrigin.x, dy = _dragOrigin.y - now.y;
    CGFloat delta = fabs(dx) >= fabs(dy) ? dx * 12 / 35 : dy;
    int z = (int)round(_startZoom + delta / .8);
    self.owner.zoom = MIN(200, MAX(100, z));
    [self.owner resizeDisplay];
}
- (void)mouseUp:(NSEvent *)event {
    if (_startZoom) jx_set_zoom(self.owner.zoom);
    _startZoom = 0;
}
- (void)rightMouseDown:(NSEvent *)event {
    [self toggleZoom];
}
- (void)toggleZoom {
    self.menuVisible = !self.menuVisible;
    self.hover = 0;
    self.needsDisplay = YES;
}
- (NSColor *)ink:(JXAction)item { return rgb(self.hover == item ? 0xb4b4b4 : 0x969696); }
- (void)paintContent:(NSRect)dirty {
    JXController *state = self.owner;
    CGContextRef g = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(g);
    CGContextScaleCTM(g, NSWidth(self.bounds) / 350., NSHeight(self.bounds) / 120.);
    [self.art drawInRect:NSMakeRect(0, 0, 350, 120) fromRect:NSZeroRect
               operation:NSCompositingOperationCopy fraction:1 respectFlipped:YES hints:nil];
    // The source image uses bottom-left coordinates. Reuse the right-arrow key.
    CGFloat sx = self.art.size.width / 350., sy = self.art.size.height / 120.;
    NSRect key = NSMakeRect(NSMinX(nextRect) * sx, (120 - NSMaxY(nextRect)) * sy,
                            NSWidth(nextRect) * sx, NSHeight(nextRect) * sy);
    [self.art drawInRect:minimizeRect fromRect:key operation:NSCompositingOperationCopy
                fraction:1 respectFlipped:YES hints:nil];
    [[self ink:Minimize] setFill];
    NSRectFill(NSMakeRect(NSMidX(minimizeRect) - 5, 9, 10, 2));
    int row = state.selected;
    NSString *name = jx_count() ? str(jx_name(row)) : @"Set up accounts";
    NSString *code = jx_count() ? str(jx_code(row, state.next, 0)) : @"";
    NSString *digits = code.length == 6
        ? [NSString stringWithFormat:@"%@ %@", [code substringToIndex:3], [code substringFromIndex:3]]
        : @"--- ---";
    NSColor *color = rgb(state.next ? 0x960000 : 0);
    [self.lcd paint:digits sample:@"888 888" in:NSMakeRect(36, 38, 199, 42) color:color];
    [self.lcd paint:@"Copy" sample:@"Copy" in:NSMakeRect(263, 33, 46, 17)
              color:rgb(row == state.copied ? 0x960000 : 0)];
    [self.lcd paint:@"Next" sample:@"Next" in:NSMakeRect(263, 61, 46, 17) color:color];
    if (jx_count() && jx_mark(row, 2)) mark(26, color);
    if (jx_count() && jx_mark(row, 3)) mark(245, color);

    NSFont *font = mono(16);
    text(name, NSMakeRect(22, 0, 177, 19), font, rgb(0x969696), NSTextAlignmentLeft);
    text(@"<", previousRect, font, [self ink:CycleBack], NSTextAlignmentCenter);
    text(@">", nextRect, font, [self ink:Cycle], NSTextAlignmentCenter);
    text(@"x", closeRect, font, [self ink:Close], NSTextAlignmentCenter);
    text(state.expanded ? @"Hide ▴" : @"Show ▾", expandRect, font, [self ink:Expand], NSTextAlignmentCenter);
    text(@"Edit", editRect, font, [self ink:Edit], NSTextAlignmentCenter);
    text(@"◢", resizeRect, font, [self ink:Resize], NSTextAlignmentCenter);
    if (self.menuVisible) {
        [rgb(0x242733) setFill];
        [[NSBezierPath bezierPathWithRoundedRect:zoomRect xRadius:4 yRadius:4] fill];
        for (int i = 0; i < 5; i++) {
            int z = 100 + i * 25;
            NSColor *ink = rgb(self.hover == ZoomFirst + i ? 0xffffff :
                               state.zoom == z ? 0xc1da59 : 0xdddddd);
            text([NSString stringWithFormat:@"%d%%", z], NSMakeRect(15 + i * 64, 35, 64, 46),
                 font, ink, NSTextAlignmentCenter);
        }
    }
    CGContextRestoreGState(g);
}
@end

@implementation JXList
- (CGFloat)factor { return self.owner.zoom / 100.; }
- (void)resetCursorRects {
    [super resetCursorRects];
    NSRect viewport = self.visibleRect;
    if (NSIsEmptyRect(viewport)) return;
    CGFloat h = 24 * self.factor + 3;
    int limit = MIN(jx_count(), (int)ceil(NSMaxY(viewport) / h));
    for (int i = MAX(0, (int)floor(NSMinY(viewport) / h)); i < limit; ++i) {
        NSRect row = NSMakeRect(0, i * h + 3, NSWidth(self.bounds), h - 3);
        NSRect area = NSIntersectionRect(row, viewport);
        if (!NSIsEmptyRect(area)) [self addCursorRect:area cursor:NSCursor.pointingHandCursor];
    }
}
- (NSInteger)actionAt:(NSPoint)p {
    CGFloat h = 24 * self.factor + 3;
    int row = (int)floor((p.y - 3) / h);
    if (row < 0 || row >= jx_count() || p.y >= (row + 1) * h) return 0;
    return p.x < NSWidth(self.bounds) - 4 - 22 * self.factor ? row + 1 : -row - 1;
}
- (void)mouseDown:(NSEvent *)event {
    NSInteger row = [self actionAt:[self convertPoint:event.locationInWindow fromView:nil]];
    if (row > 0) [self.owner copyRow:(int)row - 1 next:NO];
    if (row < 0) [self.owner selectRow:(int)-row - 1];
}
- (void)paintContent:(NSRect)dirty {
    [rgb(0x222531) setFill];
    NSRectFill(dirty);
    CGFloat s = self.factor, h = 24 * s + 3, width = NSWidth(self.bounds) - 9 - 22 * s;
    NSFont *font = mono(11 * s);
    int first = MAX(0, (int)floor(NSMinY(dirty) / h));
    int limit = MIN(jx_count(), (int)ceil(NSMaxY(dirty) / h));
    for (int i = first; i < limit; i++) {
        BOOL active = i == self.owner.selected;
        BOOL copied = i == self.owner.copied;
        NSRect body = NSMakeRect(3, 3 + i * h, width, h - 3);
        NSRect arrow = NSMakeRect(6 + width, NSMinY(body), 22 * s, h - 3);
        [rgb(copied ? 0xb1cc57 : self.hover == i + 1 ? 0xd9e3bc : 0xe9e9eb) setFill];
        [[NSBezierPath bezierPathWithRoundedRect:body xRadius:3 yRadius:3] fill];
        [rgb(active ? 0xb1cc57 : self.hover == -i - 1 ? 0xd9e3bc : 0xe9e9eb) setFill];
        [[NSBezierPath bezierPathWithRoundedRect:arrow xRadius:3 yRadius:3] fill];
        NSRect half = NSInsetRect(body, 5 * s, 0);
        half.size.width /= 2;
        text(str(jx_name(i)), half, font, rgb(0x20222b), NSTextAlignmentLeft);
        half.origin.x += half.size.width;
        NSString *digits = str(jx_code(i, 0, 0));
        NSString *code = [NSString stringWithFormat:@"%@%@%@", jx_mark(i, 2) ? @"*" : @" ",
                          digits, jx_mark(i, 3) ? @"*" : @" "];
        text(code, half, font, rgb(0x20222b), NSTextAlignmentRight);
        text(active ? @"✓" : @"↑", arrow, font, rgb(0x20222b), NSTextAlignmentCenter);
    }
}
@end


@interface JXEditorWindow : NSWindow
@property(nonatomic,weak) JXController *owner;
@end
@implementation JXEditorWindow
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    NSEventModifierFlags mask = event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask;
    if (!self.attachedSheet && (mask == NSEventModifierFlagCommand || mask == NSEventModifierFlagControl)
        && [event.charactersIgnoringModifiers.lowercaseString isEqualToString:@"v"] && [self.owner pasteQR:NO])
        return YES;
    return [super performKeyEquivalent:event];
}
@end

static NSWindow *newWindow(Class klass, NSWindowStyleMask style, NSString *title, CGFloat w, CGFloat h) {
    NSWindow *window = [[klass alloc] initWithContentRect:NSMakeRect(0, 0, w, h)
        styleMask:style backing:NSBackingStoreBuffered defer:NO];
    window.title = title;
    window.releasedWhenClosed = NO;
    Class background = klass == JXWindow.class ? JXFlipped.class : JXBackground.class;
    window.contentView = [[background alloc] initWithFrame:NSMakeRect(0, 0, w, h)];
    window.restorable = NO;
    if (klass != JXWindow.class) [window center];
    return window;
}

static NSRect defaultDisplayFrame(NSSize size, NSRect work) {
    CGFloat room = MIN(NSWidth(work) - size.width, NSHeight(work) - size.height);
    CGFloat inset = MAX(0, MIN(size.height, room));
    return NSMakeRect(NSMaxX(work) - size.width - inset, NSMaxY(work) - size.height - inset,
                      size.width, size.height);
}

static NSRect fitDisplay(NSRect frame, NSRect work) {
    return NSContainsRect(work, frame) ? frame : defaultDisplayFrame(frame.size, work);
}

static void makeMenus(void) {
    NSMenu *bar = [NSMenu new];
    NSMenu *app = [[NSMenu alloc] initWithTitle:@"jAuthX Rust"];
    [bar addItemWithTitle:@"" action:nil keyEquivalent:@""].submenu = app;
    [app addItemWithTitle:@"Hide jAuthX Rust" action:@selector(hide:) keyEquivalent:@"h"];
    [app addItemWithTitle:@"Quit jAuthX Rust" action:@selector(terminate:) keyEquivalent:@"q"];
    NSMenu *file = [[NSMenu alloc] initWithTitle:@"File"];
    [bar addItemWithTitle:@"File" action:nil keyEquivalent:@""].submenu = file;
    [file addItemWithTitle:@"Close" action:@selector(performClose:) keyEquivalent:@"w"];
    NSMenu *edit = [[NSMenu alloc] initWithTitle:@"Edit"];
    [bar addItemWithTitle:@"Edit" action:nil keyEquivalent:@""].submenu = edit;
    [edit addItemWithTitle:@"Undo" action:@selector(undo:) keyEquivalent:@"z"];
    [edit addItemWithTitle:@"Redo" action:@selector(redo:) keyEquivalent:@"Z"];
    [edit addItem:[NSMenuItem separatorItem]];
    [edit addItemWithTitle:@"Cut" action:@selector(cut:) keyEquivalent:@"x"];
    [edit addItemWithTitle:@"Copy" action:@selector(copy:) keyEquivalent:@"c"];
    [edit addItemWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
    [edit addItemWithTitle:@"Select All" action:@selector(selectAll:) keyEquivalent:@"a"];
    NSApp.mainMenu = bar;
}

@implementation JXController
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    makeMenus();
    [NSApp activateIgnoringOtherApps:YES];
    if (self.failure) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = self.failure;
        alert.informativeText = @"Your data has not been replaced.";
        [alert runModal];
        [NSApp terminate:nil];
        return;
    }
    // Keep the display, account list and timer uncreated until unlock or
    // the first successful Save. Reopening from the Dock cannot reveal them.
    if (jx_locked()) [self ask:Login];
    else if (jx_keychain() && !jx_count()) [self openKeychainEditor];
    else if (jx_needs_setup()) [self ask:Setup];
    else [self showDisplay];
}
- (void)showDisplay {
    self.zoom = jx_zoom();
    self.copied = -1;
    self.display = (JXWindow *)newWindow(JXWindow.class, NSWindowStyleMaskBorderless | NSWindowStyleMaskMiniaturizable,
        jx_demo() ? @"jAuthX Rust · Demo" : @"jAuthX Rust", 350, 120);
    self.display.acceptsMouseMovedEvents = YES;
    self.display.backgroundColor = rgb(0x222531);
    self.panel = [[JXPanel alloc] initWithFrame:NSZeroRect];
    self.panel.owner = self;
    self.panel.lcd = [JXLCD new];
    self.panel.art = [[NSImage alloc] initWithData:asset(0)];
    self.strip = [[JXTimerStrip alloc] initWithFrame:NSZeroRect];
    self.strip.panel = self.panel;
    self.list = [[JXList alloc] initWithFrame:NSZeroRect];
    self.list.owner = self;
    self.scroll = [NSScrollView new];
    // Only the lightweight document spans every account. Keep the actual
    // row bitmap bounded by the viewport, even for very long lists.
    self.scroll.documentView = [JXFlipped new];
    [self.scroll.documentView addSubview:self.list];
    self.scroll.contentView.postsBoundsChangedNotifications = YES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(listScrolled:)
        name:NSViewBoundsDidChangeNotification object:self.scroll.contentView];
    self.scroll.drawsBackground = NO;
    self.scroll.autohidesScrollers = YES;
    self.scroll.hasVerticalScroller = YES;
    [self.display.contentView addSubview:self.panel];
    [self.display.contentView addSubview:self.strip];
    [self.display.contentView addSubview:self.scroll];
    if (!jx_demo() && !NSProcessInfo.processInfo.environment[@"JAUTH_HOME"])
        self.displayPositionKey = jx_public_profile() ? @"JAuthXPublicTopLeft" : @"JAuthXTopLeft";
    [self placeDisplay];
    self.display.delegate = self;
    [self.display makeKeyAndOrderFront:nil];
    [self tick];
    if (!jx_count()) [self edit];
    if (jx_demo() && [NSProcessInfo.processInfo.arguments containsObject:@"--self-test"]) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self selfTest]; });
    }
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)visible {
    if (sender.isHidden) [sender unhide:nil];
    if (self.display.isMiniaturized) [self.display deminiaturize:nil];
    [self.display makeKeyAndOrderFront:nil];
    [(self.editor ?: self.prompt) makeKeyAndOrderFront:nil];
    return YES;
}
- (void)placeDisplay {
    // Check the original corner with today's zoom and list height, before
    // AppKit can adjust an out-of-bounds saved frame to the screen edge.
    [self resizeDisplay];
    NSArray<NSScreen *> *screens = NSScreen.screens;
    NSScreen *target = screens.firstObject;
    if (!target) return;
    NSRect frame = self.display.frame;
    NSArray *point = self.displayPositionKey ?
        [NSUserDefaults.standardUserDefaults arrayForKey:self.displayPositionKey] : nil;
    if (point.count != 2 || ![point[0] isKindOfClass:NSNumber.class] || ![point[1] isKindOfClass:NSNumber.class]
        || !isfinite([point[0] doubleValue]) || !isfinite([point[1] doubleValue])) {
        [self.display setFrame:defaultDisplayFrame(frame.size, target.visibleFrame) display:NO];
        return;
    }
    frame.origin = NSMakePoint([point[0] doubleValue], [point[1] doubleValue] - NSHeight(frame));
    // Prefer the screen with the most overlap, or the primary if it was unplugged.
    CGFloat best = 0;
    for (NSScreen *screen in screens) {
        NSRect overlap = NSIntersectionRect(frame, screen.frame);
        CGFloat area = NSWidth(overlap) * NSHeight(overlap);
        if (area > best) { best = area; target = screen; }
    }
    [self.display setFrame:fitDisplay(frame, target.visibleFrame) display:NO];
}
- (void)windowDidMove:(NSNotification *)note {
    if (note.object != self.display || !self.displayPositionKey || self.resizingDisplay || !self.display.isVisible)
        return;
    NSRect frame = self.display.frame;
    [NSUserDefaults.standardUserDefaults setObject:@[@(NSMinX(frame)), @(NSMaxY(frame))]
                                           forKey:self.displayPositionKey];
}
- (void)listScrolled:(NSNotification *)note {
    if (!self.expanded) return;
    NSRect viewport = self.scroll.documentVisibleRect;
    if (NSIsEmptyRect(viewport) || NSEqualRects(self.list.frame, viewport)) return;
    self.list.frame = viewport;
    // Keep drawing and hit testing in document coordinates.
    [self.list setBoundsOrigin:viewport.origin];
    [self.display invalidateCursorRectsForView:self.list];
    self.list.needsDisplay = YES;
}
- (void)resizeDisplay {
    CGFloat s = self.zoom / 100., h = round(80 * s), w = round(h * 35 / 12);
    CGFloat fullList = jx_count() * (24 * s + 3) + 3;
    CGFloat list = self.expanded ? round(MIN(fullList, 220 * s)) : 0;
    NSRect f = self.display.frame, bounds = self.display.screen.visibleFrame;
    NSRect next = NSMakeRect(f.origin.x, NSMaxY(f) - h - list, w, h + list);
    if (!NSIsEmptyRect(bounds)) {
        next.origin.x = MAX(NSMinX(bounds), MIN(next.origin.x, NSMaxX(bounds) - w));
        next.origin.y = MAX(NSMinY(bounds), MIN(next.origin.y, NSMaxY(bounds) - h - list));
    }
    self.resizingDisplay = YES;
    [self.display setFrame:next display:NO];
    self.resizingDisplay = NO;
    self.panel.frame = NSMakeRect(0, 0, w, h);
    [self.display invalidateCursorRectsForView:self.panel];
    // Align the overlay to whole points and keep padding for antialiasing.
    self.strip.frame = NSIntegralRect(NSMakeRect(35 * w / 350, 89 * h / 120,
                                                 268 * w / 350, 7 * h / 120));
    self.strip.needsDisplay = YES;
    self.scroll.hidden = !self.expanded;
    if (self.expanded) {
        self.scroll.frame = NSMakeRect(0, h, w, list);
        self.scroll.hasVerticalScroller = fullList > list + .5;
        [self.scroll tile];
        self.scroll.documentView.frame = NSMakeRect(0, 0, self.scroll.contentSize.width, MAX(list, fullList));
        [self listScrolled:nil];
        [self.display invalidateCursorRectsForView:self.list];
        self.list.needsDisplay = YES;
    }
    self.panel.needsDisplay = YES;
}
- (void)refreshAtTime:(NSTimeInterval)now {
    long long period = (long long)now / 30;
    self.strip.needsDisplay = YES;
    if (period != self.period) {
        self.period = period;
        self.panel.needsDisplay = YES;
        if (self.expanded) self.list.needsDisplay = YES;
    }
}
- (void)tick {
    [self.timer invalidate];
    self.timer = nil;
    if (!(self.display.occlusionState & NSWindowOcclusionStateVisible)) return;
    NSTimeInterval now = NSDate.date.timeIntervalSince1970;
    [self refreshAtTime:now];
    __weak JXController *weak = self;
    self.timer = [NSTimer timerWithTimeInterval:2 - fmod(now, 2) repeats:NO
                                         block:^(NSTimer *t) { (void)t; [weak tick]; }];
    [NSRunLoop.mainRunLoop addTimer:self.timer forMode:NSRunLoopCommonModes];
}
- (void)windowDidChangeOcclusionState:(NSNotification *)note {
    if (note.object == self.display) [self tick];
}
- (void)resetCopy {
    [self.feedback invalidate];
    self.feedback = nil;
    self.copied = -1;
    self.panel.needsDisplay = YES;
    self.list.needsDisplay = YES;
}
- (void)selectRow:(int)row {
    self.selected = row;
    self.next = NO;
    [self resetCopy];
}
- (void)copyRow:(int)row next:(BOOL)next {
    if (row < 0 || row >= jx_count()) return;
    NSString *value = str(jx_code(row, next, 1));
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    if (![board setString:value forType:NSPasteboardTypeString]) { NSBeep(); return; }
    [self resetCopy];
    self.copied = row;
    __weak JXController *weak = self;
    self.feedback = [NSTimer scheduledTimerWithTimeInterval:.5 repeats:NO
                                                      block:^(NSTimer *t) { (void)t; [weak resetCopy]; }];
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    if (sender == self.prompt && sender.sheetParent) {
        [self dismiss:nil];
        return NO;
    }
    return YES;
}
- (void)windowWillClose:(NSNotification *)note {
    if (note.object == self.display) [NSApp terminate:nil];
    if (note.object == self.editor) {
        for (NSArray *row in self.rows) for (NSTextField *f in row) f.stringValue = @"";
        self.rows = nil; self.deletes = nil; self.editorScroll = nil; self.editor = nil;
        self.pinButton = nil; self.addButton = nil; self.keychainButton = nil;
        self.saveButton = nil; self.cancelButton = nil;
        self.headers = nil; self.message = nil; self.actions = nil;
        jx_cancel();
        if (!self.display) [NSApp terminate:nil];
    }
    if (note.object == self.prompt) [self clearPromptAccepted:NO];
}
- (void)windowDidResize:(NSNotification *)note {
    if (note.object == self.editor) [self layoutEditor];
}
- (void)openKeychainEditor {
    const char *error = jx_begin(NULL);
    if (!error) {
        [self openEditor];
        if (!jx_count()) [self notice:@"Add a key or import a .jauthx file, then Save."];
        return;
    }
    NSAlert *alert = [NSAlert new];
    alert.messageText = str(error);
    [alert runModal];
    if (!self.display) [NSApp terminate:nil];
}
- (void)edit {
    if (self.authenticating) return;
    if (self.editor || self.prompt) {
        [(self.editor ?: self.prompt) makeKeyAndOrderFront:nil];
        return;
    }
    if (jx_keychain()) {
        self.authenticating = YES;
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            int allowed = jx_auth();
            dispatch_async(dispatch_get_main_queue(), ^{
                self.authenticating = NO;
                if (allowed == 1) [self openKeychainEditor];
            });
        });
        return;
    }
    [self ask:jx_count() ? Login : Setup];
}


// Authentication and transfer prompts live in their own windows. Editing a
// transfer password never rebuilds the account fields or commits a draft.
- (NSTextField *)passwordAt:(NSRect)rect tag:(NSInteger)tag secure:(BOOL)secure {
    NSTextField *field = secure ? [[NSSecureTextField alloc] initWithFrame:rect]
                                : [[NSTextField alloc] initWithFrame:rect];
    field.tag = tag;
    field.font = [NSFont systemFontOfSize:14];
    field.usesSingleLineMode = YES;
    field.target = self;
    field.action = @selector(submit:);
    [(NSTextFieldCell *)field.cell setSendsActionOnEndEditing:NO];
    [self.prompt.contentView addSubview:field];
    return field;
}
- (void)passwordButtonAt:(NSPoint)p tag:(NSInteger)tag {
    NSButton *b = button(self.prompt.contentView, @"", self, @selector(togglePassword:));
    b.frame = NSMakeRect(p.x, p.y, 30, 26);
    b.bezelStyle = NSBezelStyleRegularSquare;
    b.bordered = NO;
    b.image = [NSImage imageWithSystemSymbolName:@"eye" accessibilityDescription:@"Show"];
    b.tag = tag;
}
- (void)togglePassword:(NSButton *)sender {
    NSTextField *old = sender.tag == 1 ? self.first : self.repeat;
    BOOL mask = ![old isKindOfClass:NSSecureTextField.class];
    NSTextField *field = [self passwordAt:old.frame tag:sender.tag secure:mask];
    field.stringValue = old.stringValue;
    field.placeholderString = old.placeholderString;
    field.nextKeyView = old.nextKeyView;
    [old removeFromSuperview];
    old.stringValue = @"";
    if (sender.tag == 1) self.first = field;
    else self.repeat = field;
    if (self.repeat) self.first.nextKeyView = self.repeat;
    sender.image = [NSImage imageWithSystemSymbolName:mask ? @"eye" : @"eye.slash"
                           accessibilityDescription:mask ? @"Show" : @"Hide"];
    [self.prompt makeFirstResponder:field];
}
- (void)ask:(JXPrompt)mode {
    if (self.prompt) return;
    self.mode = mode;
    NSString *title = @[@"Enter PIN", @"Set PIN", @"Change PIN · applies on Save",
                        @"Import accounts", @"Export · 12 or more characters", @"Create file PIN"][mode];
    BOOL login = mode == Login, twice = mode != ImportFile && !login;
    BOOL retainedCopy = mode == FilePIN && jx_count() > 0;
    CGFloat w = login ? 326 : 420, h = login ? 72 : twice ? 155 : 118;
    if (retainedCopy) h += 24;
    Class windowClass = login && !self.display ? JXUnlockWindow.class : NSWindow.class;
    self.prompt = newWindow(windowClass, NSWindowStyleMaskTitled | NSWindowStyleMaskClosable,
                            title, w, h);
    self.prompt.delegate = self;
    NSView *view = self.prompt.contentView;
    NSButton *ok = button(view, @"OK", self, @selector(submit:));
    NSButton *cancel = button(view, @"Cancel", self, @selector(dismiss:));
    cancel.keyEquivalent = @"\e";
    if (login) {
        NSImageView *icon = [NSImageView imageViewWithImage:[[NSImage alloc] initWithData:asset(2)]];
        icon.frame = NSMakeRect(w - 48, 9, 38, 38);
        [view addSubview:icon];
        ok.frame = NSMakeRect(w - 109, 12, 59, 32);
        cancel.hidden = YES;
        self.first = [self passwordAt:NSMakeRect(12, 15, w - 153, 25) tag:1 secure:YES];
        self.first.placeholderString = @"PIN";
        [self passwordButtonAt:NSMakePoint(w - 140, 14) tag:1];
    } else {
        NSString *name = mode == ExportFile || mode == ImportFile ? @"Transfer password" : @"New PIN";
        label(view, name).frame = NSMakeRect(16, 19, 128, 20);
        self.first = [self passwordAt:NSMakeRect(152, 15, w - 200, 25) tag:1 secure:YES];
        if ((mode == Setup || mode == Change || mode == FilePIN) && jx_public_profile())
            self.first.placeholderString = @"8+ characters";
        [self passwordButtonAt:NSMakePoint(w - 45, 14) tag:1];
        if (twice) {
            label(view, @"Repeat").frame = NSMakeRect(16, 56, 128, 20);
            self.repeat = [self passwordAt:NSMakeRect(152, 52, w - 200, 25) tag:2 secure:YES];
            [self passwordButtonAt:NSMakePoint(w - 45, 51) tag:2];
            self.first.nextKeyView = self.repeat;
        }
        if (retainedCopy) {
            NSTextField *hint = label(view, @"The existing copy will stay in macOS Keychain.");
            hint.frame = NSMakeRect(16, 86, w - 32, 20);
            hint.font = [NSFont systemFontOfSize:12];
            hint.textColor = NSColor.secondaryLabelColor;
        }
        ok.frame = NSMakeRect(w / 2 - 88, h - 43, 86, 32);
        cancel.frame = NSMakeRect(w / 2 + 2, h - 43, 86, 32);
    }
    self.errorLabel = label(view, @"");
    self.errorLabel.frame = NSMakeRect(12, login ? 46 : h - 66, w - 24, 21);
    self.errorLabel.font = [NSFont systemFontOfSize:12];
    self.errorLabel.textColor = NSColor.systemRedColor;
    self.prompt.initialFirstResponder = self.first;
    if (self.editor) [self.editor beginSheet:self.prompt completionHandler:nil];
    else [self.prompt makeKeyAndOrderFront:nil];
    [self.prompt makeFirstResponder:self.first];
}
- (void)clearPromptAccepted:(BOOL)accepted {
    self.first.stringValue = @"";
    self.repeat.stringValue = @"";
    self.first = nil; self.repeat = nil; self.errorLabel = nil;
    self.prompt = nil; self.transfer = nil;
    if (!accepted && self.mode == FilePIN && self.editor) [self restoreKeychain];
    if (!accepted && !self.display && !self.editor) [NSApp terminate:nil];
}
- (void)finishPromptAccepted:(BOOL)accepted {
    NSWindow *prompt = self.prompt;
    if (!prompt) return;
    prompt.delegate = nil;
    if (prompt.sheetParent) [prompt.sheetParent endSheet:prompt];
    else [prompt close];
    [self clearPromptAccepted:accepted];
}
- (void)dismiss:(id)sender { [self finishPromptAccepted:NO]; }
- (void)submit:(id)sender {
    if (!self.prompt) return;
    if (self.repeat && sender == self.first) {
        [self.prompt makeFirstResponder:self.repeat];
        return;
    }
    NSString *value = self.first.stringValue;
    BOOL unlocking = self.mode == Login && !self.display;
    const char *err = NULL;
    if (self.repeat && ![value isEqualToString:self.repeat.stringValue]) {
        err = "The two values do not match.";
    } else {
        switch (self.mode) {
            case Login: case Setup:
                err = unlocking ? jx_unlock(value.UTF8String) : jx_begin(value.UTF8String);
                break;
            case Change: case FilePIN: err = jx_pin(value.UTF8String); break;
            case ImportFile: case ExportFile:
                [self syncDraft];
                err = jx_transfer(self.mode == ExportFile, self.transfer.path.UTF8String, value.UTF8String);
                break;
        }
    }
    if (err) {
        self.errorLabel.stringValue = str(err);
        self.errorLabel.toolTip = self.errorLabel.stringValue;
        if (self.mode == Login) self.first.stringValue = @"";
        [self.prompt makeFirstResponder:self.first];
        return;
    }
    [self finishPromptAccepted:YES];
    if (unlocking) {
        [self showDisplay];
        return;
    }
    switch (self.mode) {
        case Login: case Setup:
            [self openEditor];
            if (self.mode == Setup) [self notice:@"Add a key or import a .jauthx file, then Save."];
            break;
        case Change: case FilePIN:
            self.saveButton.enabled = YES;
            self.pinButton.enabled = YES;
            self.pinButton.title = @"Change PIN… *";
            [self notice:self.mode == FilePIN ? @"Save to use the new file PIN." :
                         @"PIN changed in draft. Save to apply."];
            break;
        case ImportFile: [self merged]; break;
        case ExportFile: [self notice:@"Encrypted transfer file saved."]; break;
    }
}


- (void)openEditor {
    JXEditorWindow *window = (JXEditorWindow *)newWindow(JXEditorWindow.class,
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable,
        jx_demo() ? @"Edit · Demo · changes are temporary" : @"Edit", 840, 420);
    self.editor = window;
    window.owner = self;
    window.contentMinSize = NSMakeSize(640, 270);
    NSView *view = window.contentView;
    self.headers = @[label(view, @"Provider"), label(view, @"Secret"),
                     label(view, @"Prefix"), label(view, @"Suffix")];
    for (NSTextField *header in self.headers) header.font = [NSFont boldSystemFontOfSize:13];
    self.editorScroll = [NSScrollView new];
    self.editorScroll.hasVerticalScroller = YES;
    self.editorScroll.autohidesScrollers = NO;
    self.editorScroll.hasHorizontalScroller = NO;
    self.editorScroll.drawsBackground = NO;
    self.editorScroll.documentView = [JXFlipped new];
    [view addSubview:self.editorScroll];
    self.message = label(view, @"");
    self.message.textColor = NSColor.secondaryLabelColor;
    self.message.font = [NSFont systemFontOfSize:12];
    self.message.alignment = NSTextAlignmentCenter;
    BOOL allowKeychain = jx_allow_keychain();
    self.addButton = button(view, @"+", self, @selector(addAccount:));
    self.pinButton = button(view, @"Change PIN…", self, @selector(changePin:));
    self.actions = @[
        self.addButton, button(view, @"Export…", self, @selector(exportAccounts:)),
        button(view, @"Import…", self, @selector(importAccounts:)), self.pinButton,
        button(view, @"QR file…", self, @selector(qrFile:)),
        button(view, @"Paste QR", self, @selector(paste:))];
    if (allowKeychain) {
        self.keychainButton = [NSButton checkboxWithTitle:@"macOS Keychain" target:self action:@selector(keychain:)];
        [view addSubview:self.keychainButton];
        [self.keychainButton sizeToFit];
        self.keychainButton.state = jx_keychain() ? NSControlStateValueOn : NSControlStateValueOff;
        self.pinButton.enabled = self.keychainButton.state != NSControlStateValueOn;
    }
    self.saveButton = button(view, @"Save", self, @selector(save:));
    self.cancelButton = button(view, @"Cancel", self, @selector(closeEditor:));
    self.saveButton.keyEquivalent = @"s";
    self.saveButton.keyEquivalentModifierMask = NSEventModifierFlagCommand;
    self.cancelButton.keyEquivalent = @"\e";
    window.delegate = self;
    [self reloadRows];
    [window makeKeyAndOrderFront:nil];
    if (!jx_count()) [window makeFirstResponder:self.rows.firstObject.firstObject];
}
- (void)closeEditor:(id)sender { [self.editor close]; }
- (void)changePin:(id)sender { [self ask:Change]; }
- (void)restoreKeychain {
    jx_discard_pin();
    self.keychainButton.state = NSControlStateValueOn;
    self.pinButton.enabled = NO;
    self.pinButton.title = @"Change PIN…";
    self.saveButton.enabled = YES;
    [self notice:@"Using macOS Keychain."];
}
- (void)requestFilePIN {
    self.pinButton.enabled = NO;
    self.saveButton.enabled = NO;
    [self ask:FilePIN];
}
- (void)keychain:(id)sender {
    BOOL checked = self.keychainButton.state == NSControlStateValueOn;
    if (!jx_keychain()) {
        // Do not discard an existing file draft if the user changes their mind.
        self.pinButton.enabled = !checked;
        [self notice:checked ? @"Save to switch to macOS Keychain. The file copy will remain." :
                               @"Save to apply changes to the file."];
    } else if (checked) {
        [self restoreKeychain];
    } else {
        [self requestFilePIN];
    }
}
- (void)notice:(NSString *)s {
    self.message.stringValue = s;
    self.message.toolTip = s;
}
- (void)layoutEditor {
    if (!self.editorScroll) return;
    CGFloat width = NSWidth(self.editor.contentView.bounds);
    CGFloat height = NSHeight(self.editor.contentView.bounds);
    CGFloat y = height - 75 - (self.keychainButton ? 26 : 0);
    self.saveButton.frame = NSMakeRect(floor(width / 2) - 96, height - 42, 92, 32);
    self.cancelButton.frame = NSMakeRect(floor(width / 2) + 4, height - 42, 92, 32);
    if (self.keychainButton) {
        CGFloat w = NSWidth(self.keychainButton.frame);
        self.keychainButton.frame = NSMakeRect(floor((width - w) / 2), y + 30, w, 22);
    }
    self.message.frame = NSMakeRect(12, y - 24, width - 24, 20);
    CGFloat widths[] = { 42, 90, 90, 132, 90, 96 };
    CGFloat x = floor((width - 560) / 2);
    for (int i = 0; i < 6; i++) {
        self.actions[i].frame = NSMakeRect(x, y, widths[i], 30);
        x += widths[i] + 4;
    }
    self.editorScroll.frame = NSMakeRect(12, 34, width - 24, NSMinY(self.message.frame) - 38);
    [self.editorScroll tile];
    NSSize size = self.editorScroll.contentSize;
    NSView *document = self.editorScroll.documentView;
    document.frame = NSMakeRect(0, 0, size.width, MAX(size.height, self.rows.count * 31 + 3));
    CGFloat col = floor((size.width - 38) / 4);
    for (int j = 0; j < 4; j++) {
        self.headers[j].frame = NSMakeRect(14 + col * j, 10, col - 5, 20);
        for (NSUInteger i = 0; i < self.rows.count; i++) {
            self.rows[i][j].frame = NSMakeRect(2 + col * j, 3 + 31 * i, col - 6, 24);
        }
    }
    for (NSUInteger i = 0; i < self.deletes.count; i++) {
        NSButton *b = self.deletes[i];
        b.frame = NSMakeRect(4 * col, 1 + 31 * i, 36, 28);
        b.enabled = self.rows.count > 1;
    }
    self.addButton.enabled = self.rows.count < 500;
}
- (void)appendRow:(int)index {
    NSView *document = self.editorScroll.documentView;
    NSMutableArray<NSTextField *> *fields = [NSMutableArray arrayWithCapacity:4];
    NSTextField *prev = self.rows.lastObject.lastObject;
    for (int col = 0; col < 4; col++) {
        NSTextField *f = [NSTextField new];
        f.usesSingleLineMode = YES;
        f.lineBreakMode = NSLineBreakByClipping;
        f.font = [NSFont monospacedSystemFontOfSize:13 weight:NSFontWeightRegular];
        f.stringValue = index >= 0 ? str(jx_field(index, col)) : @"";
        [f setAccessibilityLabel:self.headers[col].stringValue];
        [document addSubview:f];
        [fields addObject:f];
        prev.nextKeyView = f;
        prev = f;
    }
    [self.rows addObject:fields];
    [self.deletes addObject:button(document, @"−", self, @selector(deleteRow:))];
}
- (void)reloadRows {
    [self.editor makeFirstResponder:nil];
    NSView *document = self.editorScroll.documentView;
    document.subviews = @[];
    self.rows = [NSMutableArray array];
    self.deletes = [NSMutableArray array];
    int n = jx_rows();
    for (int i = 0; i < n; i++) [self appendRow:i];
    if (!n) [self appendRow:-1];
    [self layoutEditor];
}
- (void)deleteRow:(NSButton *)button {
    NSUInteger i = [self.deletes indexOfObject:button];
    if (self.rows.count < 2 || i == NSNotFound) return;
    [self.editor makeFirstResponder:nil];
    for (NSTextField *f in self.rows[i]) [f removeFromSuperview];
    [button removeFromSuperview];
    [self.rows removeObjectAtIndex:i];
    [self.deletes removeObjectAtIndex:i];
    if (i > 0 && i < self.rows.count)
        self.rows[i - 1].lastObject.nextKeyView = self.rows[i].firstObject;
    [self layoutEditor];
}
- (void)addAccount:(id)sender {
    if (self.rows.count >= 500) return;
    [self appendRow:-1];
    [self layoutEditor];
    NSTextField *name = self.rows.lastObject.firstObject;
    [name scrollRectToVisible:name.bounds];
    [self.editor makeFirstResponder:name];
}
- (void)syncDraft {
    [self.editor makeFirstResponder:nil];
    jx_clear();
    for (NSArray<NSTextField *> *fields in self.rows) {
        jx_add(fields[0].stringValue.UTF8String, fields[1].stringValue.UTF8String,
               fields[2].stringValue.UTF8String, fields[3].stringValue.UTF8String);
    }
}
- (void)merged {
    NSString *status = str(jx_notice());
    [self reloadRows];
    [self notice:status];
    NSTextField *last = self.rows.lastObject.lastObject;
    [last scrollRectToVisible:last.bounds];
}
- (void)store:(BOOL)target {
    NSString *name = jx_count() ? str(jx_name(self.selected)) : nil;
    const char *err = jx_save(target);
    if (err) { [self notice:str(err)]; return; }
    if (!self.display) {
        [self showDisplay];
    } else {
        int selected = 0;
        for (int i = 0; name && i < jx_count(); i++)
            if ([name isEqualToString:str(jx_name(i))]) { selected = i; break; }
        [self selectRow:selected];
        [self resizeDisplay];
    }
    [self.editor close];
}
- (void)save:(id)sender {
    if (self.prompt || !self.saveButton.enabled) return;
    [self syncDraft];
    BOOL target = self.keychainButton.state == NSControlStateValueOn;
    if (!target || jx_keychain()) { [self store:target]; return; }
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"Use macOS Keychain?";
    alert.informativeText = @"Edit will require Touch ID or your Mac password. The file copy will remain.";
    [alert addButtonWithTitle:@"Switch and save"];
    [alert addButtonWithTitle:@"Cancel"];
    [alert beginSheetModalForWindow:self.editor completionHandler:^(NSModalResponse result) {
        if (result == NSAlertFirstButtonReturn) [self store:target];
    }];
}


- (void)exportAccounts:(id)sender {
    NSSavePanel *panel = NSSavePanel.savePanel;
    panel.nameFieldStringValue = @"accounts.jauthx";
    panel.prompt = @"Export";
    panel.message = @"Choose a new file for the encrypted transfer.";
    [panel beginSheetModalForWindow:self.editor completionHandler:^(NSModalResponse result) {
        if (result != NSModalResponseOK || !panel.URL) return;
        self.transfer = panel.URL;
        [self ask:ExportFile];
    }];
}
- (void)pick:(BOOL)qr {
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.prompt = qr ? @"QR file" : @"Import";
    panel.canChooseDirectories = NO;
    panel.allowsMultipleSelection = NO;
    [panel beginSheetModalForWindow:self.editor completionHandler:^(NSModalResponse result) {
        if (result != NSModalResponseOK || !panel.URL) return;
        if (qr) [self scan:panel.URL data:nil];
        else { self.transfer = panel.URL; [self ask:ImportFile]; }
    }];
}
- (void)importAccounts:(id)sender { [self pick:NO]; }
- (void)qrFile:(id)sender { [self pick:YES]; }
- (void)scan:(NSURL *)url data:(NSData *)data {
    [self syncDraft];
    const char *error = jx_qr(url.path.UTF8String, data.bytes, data.length);
    if (error) [self notice:str(error)];
    else [self merged];
}
- (void)paste:(id)sender { [self pasteQR:YES]; }
- (BOOL)pasteQR:(BOOL)explicit {
    return [self pasteFrom:NSPasteboard.generalPasteboard explicit:explicit];
}
- (BOOL)pasteFrom:(NSPasteboard *)p explicit:(BOOL)explicit {
    NSArray *files = [p readObjectsForClasses:@[NSURL.class]
                                     options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    if (files.count == 1) {
        [self scan:files.firstObject data:nil];
        return YES;
    }
    NSData *image = [p dataForType:NSPasteboardTypePNG] ?: [p dataForType:NSPasteboardTypeTIFF];
    if (image.length) {
        [self scan:nil data:image];
        return YES;
    }
    if (explicit) [self notice:@"Copy a screenshot or one image file first."];
    return NO;
}

// Exercised only with --demo --self-test. Do not use the machine's pasteboard,
// authentication services, real account files or accessibility permissions.
- (void)capture:(NSWindow *)window name:(NSString *)name {
    NSView *v = window.contentView;
    [v layoutSubtreeIfNeeded];
    NSString *out = NSProcessInfo.processInfo.environment[@"JAUTH_DEMO_SNAPSHOTS"];
    if (window == self.display) {
        [self.panel displayIfNeeded];
        [self.strip displayIfNeeded];
        CALayer *layer = self.panel.layer;
        CGImageRef image = (__bridge CGImageRef)layer.contents;
        CGImageRef strip = (__bridge CGImageRef)self.strip.layer.contents;
        NSSize pixels = [self.panel convertSizeToBacking:self.panel.bounds.size];
        // The backing rect of a flipped view can have a negative origin.
        // Compose in panel-local pixels, independent of the backing origin.
        NSRect band = CGRectApplyAffineTransform(self.strip.frame,
            CGAffineTransformMakeScale(pixels.width / NSWidth(self.panel.bounds),
                                       pixels.height / NSHeight(self.panel.bounds)));
        if (!image || CFGetTypeID(image) != CGImageGetTypeID() ||
            !strip || CFGetTypeID(strip) != CGImageGetTypeID() ||
            CGImageGetWidth(strip) != (size_t)lround(NSWidth(band)) ||
            CGImageGetHeight(strip) != (size_t)lround(NSHeight(band)) ||
            NSHeight(band) > pixels.height / 10 ||
            layer.contentsScale != window.backingScaleFactor ||
            CGImageGetWidth(image) != (size_t)lround(pixels.width) ||
            CGImageGetHeight(image) != (size_t)lround(pixels.height)) exit(2);
        if (out.length) {
            CGContextRef g = CGBitmapContextCreate(NULL, CGImageGetWidth(image), CGImageGetHeight(image),
                8, 0, CGImageGetColorSpace(image), kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
            if (!g) exit(2);
            CGContextDrawImage(g, (CGRect){NSZeroPoint, pixels}, image);
            band.origin.y = pixels.height - NSMaxY(band);
            CGContextDrawImage(g, band, strip);
            CGImageRef composite = CGBitmapContextCreateImage(g);
            CGContextRelease(g);
            if (!composite) exit(2);
            NSBitmapImageRep *frame = [[NSBitmapImageRep alloc] initWithCGImage:composite];
            CGImageRelease(composite);
            NSData *png = [frame representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
            NSString *file = [@"panel-" stringByAppendingString:name];
            if (![png writeToFile:[out stringByAppendingPathComponent:file]
                          options:NSDataWritingWithoutOverwriting error:nil]) exit(3);
        }
    }
    NSBitmapImageRep *rep = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
    [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep];
    if (!rep || rep.pixelsWide < NSWidth(v.bounds)) exit(2);
    if (out.length) {
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (![png writeToFile:[out stringByAppendingPathComponent:name] options:NSDataWritingWithoutOverwriting error:nil])
            exit(3);
    }
}
- (void)selfTest {
    if (!jx_demo()) return;
#define CHECK(cond) do { if (!(cond)) { fprintf(stderr, "UI self-test failed at line %d\n", __LINE__); exit(1); } } while (0)
    CHECK(jx_count() == 7 && self.zoom == 150 && !jx_allow_keychain() && !jx_keychain());
    CHECK(!jx_locked() && !jx_needs_setup() && !jx_public_profile());
    // Demo has no saved position, just like the first launch of a new profile.
    NSRect screen = NSScreen.screens.firstObject.visibleFrame;
    NSRect initial = self.display.frame;
    CGFloat gap = MAX(0, MIN(NSHeight(initial), MIN(NSWidth(screen) - NSWidth(initial),
                                                  NSHeight(screen) - NSHeight(initial))));
    CHECK(NSMaxX(screen) - NSMaxX(initial) == gap && NSMaxY(screen) - NSMaxY(initial) == gap);
    // A move while expanded must survive reopening compact at a different zoom.
    NSString *testName = NSUUID.UUID.UUIDString;
    NSPoint corner = NSMakePoint(NSMinX(screen) + 17, NSMaxY(screen) - 17);
    self.zoom = 100;
    self.expanded = YES;
    [self resizeDisplay];
    self.displayPositionKey = testName;
    [self.display setFrameTopLeftPoint:corner];
    self.displayPositionKey = nil;
    [self.display center];
    self.zoom = 150;
    self.expanded = NO;
    self.displayPositionKey = testName;
    [self placeDisplay];
    self.displayPositionKey = nil;
    [NSUserDefaults.standardUserDefaults removeObjectForKey:testName];
    CHECK(NSMinX(self.display.frame) == corner.x && NSMaxY(self.display.frame) == corner.y);
    CHECK(NSWidth(self.display.frame) == 350 && NSHeight(self.display.frame) == 120);
    // A one-point overhang is enough. Test an offset screen and a short work area too.
    NSRect work = NSMakeRect(-1600, 35, 1600, 900);
    NSRect flush = NSMakeRect(-350, 815, 350, 120);
    CHECK(NSEqualRects(fitDisplay(flush, work), flush));
    CHECK(NSEqualRects(fitDisplay(NSOffsetRect(flush, 1, 0), work), NSMakeRect(-470, 695, 350, 120)));
    NSRect expanded = NSMakeRect(-9999, -9999, 350, 396);
    CHECK(NSEqualRects(fitDisplay(expanded, work), NSMakeRect(-746, 143, 350, 396)));
    work.size.height = 450;
    CHECK(NSEqualRects(fitDisplay(expanded, work), NSMakeRect(-404, 35, 350, 396)));
    const struct { JXAction action; int left, right, top; } buttons[] = {
        {CycleBack, 204, 236, 0}, {Cycle, 240, 272, 0}, {Minimize, 288, 316, 0}, {Close, 320, 348, 0},
        {Expand, 14, 86, 101}, {Edit, 242, 294, 101}, {Resize, 330, 350, 101}
    };
    for (size_t i = 0; i < sizeof(buttons) / sizeof(buttons[0]); ++i) {
        int x = buttons[i].left, end = buttons[i].right, y = buttons[i].top;
        CHECK([self.panel actionAt:NSMakePoint(x, y)] == buttons[i].action);
        CHECK([self.panel actionAt:NSMakePoint(end - 1, y + 18)] == buttons[i].action);
        CHECK([self.panel actionAt:NSMakePoint(x - 1, y + 9)] == Move);
        CHECK([self.panel actionAt:NSMakePoint(end, y + 9)] == Move);
        CHECK([self.panel actionAt:NSMakePoint(x, y - 1)] == Move);
        CHECK([self.panel actionAt:NSMakePoint(x, y + 19)] == Move);
    }
    // Dispatch directly to this demo panel. No global input or clipboard access.
    void (^clickArrow)(CGFloat) = ^(CGFloat x) {
        NSPoint p = [self.panel convertPoint:NSMakePoint(x, 9) toView:nil];
        [self.panel mouseDown:[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown location:p
            modifierFlags:0 timestamp:0 windowNumber:self.display.windowNumber context:nil
            eventNumber:0 clickCount:1 pressure:1]];
    };
    self.next = YES;
    self.copied = 0;
    clickArrow(220);
    CHECK(self.selected == jx_count() - 1 && !self.next && self.copied == -1);
    clickArrow(256);
    CHECK(self.selected == 0);
    clickArrow(256);
    CHECK(self.selected == 1);
    clickArrow(220);
    CHECK(self.selected == 0);
    CHECK([self.panel actionAt:NSMakePoint(265, 41)] == CopyCode);
    CHECK([self.panel actionAt:NSMakePoint(265, 73)] == Preview);
    CHECK([str(jx_code(0, 0, 1)) hasPrefix:@"demo"] && [str(jx_code(0, 0, 1)) hasSuffix:@"!"]);
    [self capture:self.display name:@"main.png"];
    id firstFrame = self.panel.layer.contents;
    id firstStrip = self.strip.layer.contents;
    NSTimeInterval start = self.period * 30;
    [self refreshAtTime:start + 28];
    [self.panel displayIfNeeded];
    [self.strip displayIfNeeded];
    CHECK(firstFrame == self.panel.layer.contents && firstStrip != self.strip.layer.contents);
    [self refreshAtTime:start + 30];
    [self.panel displayIfNeeded];
    CHECK(firstFrame != self.panel.layer.contents);
    [self tick];
    [self.panel toggleZoom];
    CHECK([self.panel actionAt:NSMakePoint(175, 52)] == ZoomFirst + 2);
    [self capture:self.display name:@"zoom.png"];
    [self.panel toggleZoom];
    self.expanded = YES;
    [self resizeDisplay];
    CHECK(NSHeight(self.display.frame) == 396);
    CHECK([self.list actionAt:NSMakePoint(320, 10)] == -1);
    CHECK([self.list actionAt:NSMakePoint(45, 55)] == 2);
    [self selectRow:1];
    self.next = YES;
    [self capture:self.display name:@"list.png"];
    CHECK(self.list.layer.contents && NSHeight(self.list.frame) == 276);
    // Scroll a long document without allocating a full-height texture.
    [self.scroll.documentView setFrameSize:NSMakeSize(NSWidth(self.list.frame), 500 * 39 + 3)];
    [self.scroll.contentView scrollToPoint:NSMakePoint(0, 78)];
    [self.scroll reflectScrolledClipView:self.scroll.contentView];
    [self.list displayIfNeeded];
    CHECK(NSMinY(self.list.bounds) == 78 && NSHeight(self.list.frame) == 276);
    NSPoint hit = [self.list convertPoint:NSMakePoint(45, NSMinY(self.scroll.contentView.bounds) + 10)
        fromView:self.scroll.contentView];
    CHECK([self.list actionAt:hit] == 3);
    CGImageRef listFrame = (__bridge CGImageRef)self.list.layer.contents;
    CHECK(listFrame && CGImageGetHeight(listFrame) == (size_t)lround(276 * self.display.backingScaleFactor));
    [self capture:self.display name:@"scrolled.png"];
    [self.scroll.contentView scrollToPoint:NSZeroPoint];
    self.zoom = 100;
    [self resizeDisplay];
    CHECK(NSWidth(self.display.frame) == 233 && NSHeight(self.panel.frame) == 80);
    CHECK([self.panel actionAt:NSMakePoint(146, 6)] == CycleBack);
    CHECK([self.panel actionAt:NSMakePoint(170, 6)] == Cycle);
    CHECK([self.panel actionAt:NSMakePoint(201, 6)] == Minimize);
    CHECK([self.panel actionAt:NSMakePoint(212, 6)] == Move);
    CHECK([self.panel actionAt:NSMakePoint(222, 6)] == Close);
    CHECK([self.panel actionAt:NSMakePoint(27, 74)] == Expand);
    CHECK([self.panel actionAt:NSMakePoint(178, 74)] == Edit);
    [self capture:self.display name:@"small.png"];
    [self edit];
    CHECK(self.mode == Login && self.prompt && !self.editor);
    [self capture:self.prompt name:@"pin.png"];
    self.first.stringValue = @"0000";
    [self submit:nil];
    CHECK(self.errorLabel.stringValue.length && !self.editor);
    self.first.stringValue = @"1234";
    [self submit:nil];
    CHECK(self.rows.count == 7 && self.editor && !self.prompt);
    [self capture:self.editor name:@"edit.png"];
    [self.editor setContentSize:NSMakeSize(640, 270)];
    [self layoutEditor];
    CHECK(!self.editorScroll.hasHorizontalScroller);
    CHECK(NSMaxX(self.deletes[0].frame) <= self.editorScroll.contentSize.width);
    CHECK(NSEqualSizes(self.rows[0][1].frame.size, self.rows[1][0].frame.size));
    CHECK(NSHeight(self.editorScroll.frame) >= 70);
    CHECK(NSMaxX(self.saveButton.frame) + 8 == NSMinX(self.cancelButton.frame));
    CHECK(NSMinY(self.saveButton.frame) > NSMaxY(self.actions.firstObject.frame));
    [self capture:self.editor name:@"minimum.png"];
    [self addAccount:nil];
    CHECK(self.rows.count == 8);
    [self deleteRow:self.deletes.lastObject];
    [self deleteRow:self.deletes.firstObject];
    CHECK(self.rows.count == 6);
    // Simulate the checkbox and sheet without touching an OS credential store.
    self.keychainButton = [NSButton checkboxWithTitle:@"Test" target:self action:@selector(keychain:)];
    [self requestFilePIN];
    CHECK(self.mode == FilePIN && self.repeat && !self.saveButton.enabled);
    [self save:nil];
    CHECK(self.editor && self.prompt && jx_count() == 7);
    [self dismiss:nil];
    CHECK(!self.prompt && self.keychainButton.state == NSControlStateValueOn);
    CHECK(self.saveButton.enabled && !self.pinButton.enabled && self.rows.count == 6);
    self.keychainButton.state = NSControlStateValueOff;
    [self requestFilePIN];
    self.first.stringValue = @"4567";
    self.repeat.stringValue = @"4566";
    [self submit:nil];
    CHECK(self.prompt && self.errorLabel.stringValue.length && !self.saveButton.enabled);
    self.repeat.stringValue = @"4567";
    [self submit:nil];
    CHECK(!self.prompt && self.saveButton.enabled && self.pinButton.enabled);
    // A pending file PIN survives toggling to Keychain and back before Save.
    self.keychainButton.state = NSControlStateValueOn;
    [self keychain:self.keychainButton];
    self.keychainButton.state = NSControlStateValueOff;
    [self keychain:self.keychainButton];
    CHECK(!self.prompt && self.pinButton.enabled);
    self.keychainButton = nil;
    [self save:nil];
    CHECK(!self.editor && self.selected == 0 && !self.next && jx_count() == 6);
    CHECK([str(jx_name(0)) isEqualToString:@"Personal"]);
    [self edit];
    self.first.stringValue = @"4567";
    [self submit:nil];
    CHECK(self.editor && self.rows.count == 6);
    NSURL *transfer = [NSURL fileURLWithPath:[NSTemporaryDirectory()
        stringByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByAppendingPathExtension:@"jauthx"]]];
    self.transfer = transfer;
    [self ask:ExportFile];
    self.first.stringValue = self.repeat.stringValue = @"example test pass";
    [self submit:nil];
    CHECK(!self.prompt && [transfer checkResourceIsReachableAndReturnError:NULL]);
    [self deleteRow:self.deletes.lastObject];
    self.transfer = transfer;
    [self ask:ImportFile];
    self.first.stringValue = @"example test pass";
    [self submit:nil];
    CHECK([NSFileManager.defaultManager removeItemAtURL:transfer error:NULL]);
    CHECK(!self.prompt && self.rows.count == 6);
    NSString *fixtures = NSProcessInfo.processInfo.environment[@"JAUTHX_FIXTURES"];
    if (fixtures.length) {
        [self scan:[NSURL fileURLWithPath:[fixtures stringByAppendingPathComponent:@"qr0.png"]] data:nil];
        CHECK(self.rows.count == 7);
        [self deleteRow:self.deletes.lastObject];
        NSPasteboard *private = [NSPasteboard pasteboardWithUniqueName];
        NSData *image = [NSData dataWithContentsOfFile:[fixtures stringByAppendingPathComponent:@"qr1.png"]];
        CHECK([private setData:image forType:NSPasteboardTypePNG]);
        CHECK([self pasteFrom:private explicit:YES] && self.rows.count == 7);
        [private releaseGlobally];
    }
    self.rows[0][0].stringValue = @"Discard me";
    [self changePin:nil];
    CHECK(!self.first.placeholderString.length);
    self.first.stringValue = self.repeat.stringValue = @"6789";
    [self submit:nil];
    CHECK(!self.prompt);
    [self closeEditor:nil];
    CHECK(!jx_rows() && [str(jx_name(0)) isEqualToString:@"Personal"]);
    CHECK(jx_begin("6789") != NULL);
    CHECK(jx_begin("4567") == NULL);
    jx_cancel();
    fprintf(stderr, "AppKit demo self-test passed.\n");
    [NSApp terminate:nil];
#undef CHECK
}
@end

void jx_run(const char *startup_error, int expanded) {
    @autoreleasepool {
        NSApplication *application = NSApplication.sharedApplication;
        [application setActivationPolicy:NSApplicationActivationPolicyRegular];
        JXController *controller NS_VALID_UNTIL_END_OF_SCOPE = [JXController new];
        controller.expanded = expanded != 0;
        controller.failure = startup_error ? str(startup_error) : nil;
        application.delegate = controller;
        [application run];
    }
}
