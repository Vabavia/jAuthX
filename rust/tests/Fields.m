// Synthetic field-paint test. Compile separately; no link to jAuthX.
// clang -fobjc-arc -fblocks -O2 -framework AppKit tests/Fields.m -o target/Fields
// Start one process per variant: Fields --native|--custom [--pin] [--typing].
// --custom --cell draws only the text in a dedicated NSView per field.
// Use --offscreen for hidden-window tests. SIGUSR1 toggles typing, SIGUSR2
// prints counters, SIGTERM reports and exits.
// --snapshot /new/path.png captures this view only, outside a timed run.
#import <AppKit/AppKit.h>
#import <signal.h>
#import <stdio.h>
#import <unistd.h>

static NSUInteger paints, firstPaints, updates, visibleUpdates, parentPaints;
static NSTimeInterval start;
static BOOL custom, pin, typing, offscreen, cell;
static NSWindow *window;
static NSBitmapImageRep *bitmap;
static NSTimer *timer;

static void report(const char *event) {
    printf("event=%s pid=%d mode=%s fields=%d elapsed=%.3f typing=%d offscreen=%d visible=%d "
           "updates=%lu visible_updates=%lu first_paints=%lu field_paints=%lu parent_paints=%lu "
           "size=%.0fx%.0f scale=%.1f cell=%d target=%.0fx%.0f\n",
           event, getpid(), custom ? "custom" : "native", pin ? 1 : 28,
           NSProcessInfo.processInfo.systemUptime - start, typing, offscreen,
           !!(window.occlusionState & NSWindowOcclusionStateVisible),
           (unsigned long)updates, (unsigned long)visibleUpdates, (unsigned long)firstPaints,
           (unsigned long)paints, (unsigned long)parentPaints,
           NSWidth(window.frame), NSHeight(window.frame), window.backingScaleFactor, cell,
           bitmap.size.width, bitmap.size.height);
    fflush(stdout);
}

// Subclasses count actual AppKit paint calls and delegate all drawing to AppKit.
@interface CountedInput : NSTextField
@end
@implementation CountedInput
- (void)drawRect:(NSRect)dirty {
    [super drawRect:dirty];
    paints++;
    if (!self.tag) firstPaints++;
}
@end

@interface CountedPIN : NSSecureTextField
@end
@implementation CountedPIN
- (void)drawRect:(NSRect)dirty {
    [super drawRect:dirty];
    paints++;
    firstPaints++;
}
@end

// No focus or synthetic key events. Both processes can paint simultaneously.
@interface FieldsWindow : NSWindow
@end

// One text-only view per row and column. Its outer frame, allocated bitmap
// and invalidation rectangle match the native controls. Only the parent
// draws the static background and border in both configurations.
@interface TextCellView : NSView
@property(nonatomic,copy) NSString *value;
@property(nonatomic,strong) NSDictionary *attributes;
@property(nonatomic) BOOL first;
@end
@implementation TextCellView
- (BOOL)isFlipped { return YES; }
- (void)drawRect:(NSRect)dirty {
    NSString *s = self.value;
    if (pin) s = [@"" stringByPaddingToLength:s.length withString:@"•" startingAtIndex:0];
    [s drawInRect:NSInsetRect(self.bounds, 2, 0) withAttributes:self.attributes];
    paints++;
    if (self.first) firstPaints++;
}
@end
@implementation FieldsWindow
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface FieldsView : NSView
- (NSRect)box:(NSUInteger)i;
- (void)step;
- (NSView *)target;
- (NSRect)targetRect;
@end
@implementation FieldsView {
    CGFloat _width;
    NSFont *_font;
    NSColor *_ink, *_fill, *_border, *_background;
    NSDictionary *_attributes;
    NSMutableArray<NSString *> *_values;
    NSView *_first;
    int _phase;
}
- (BOOL)isFlipped { return YES; }
- (BOOL)isOpaque { return YES; }
- (NSView *)target { return _first ?: self; }
- (NSRect)targetRect { return _first ? _first.bounds : [self box:0]; }
- (NSRect)box:(NSUInteger)i {
    return NSMakeRect(10 + (i % 4) * (_width + 8), 10 + (i / 4) * 32, _width, 24);
}
- (instancetype)initWithFrame:(NSRect)r {
    if (!(self = [super initWithFrame:r])) return nil;
    _width = pin ? NSWidth(r) - 20 : floor((NSWidth(r) - 44) / 4);
    _font = [NSFont monospacedSystemFontOfSize:13 weight:NSFontWeightRegular];
    _ink = [NSColor colorWithSRGBRed:.13 green:.14 blue:.17 alpha:1];
    _fill = NSColor.whiteColor;
    _border = [NSColor colorWithWhite:.8 alpha:1];
    _background = [NSColor colorWithWhite:.96 alpha:1];
    _attributes = @{NSFontAttributeName:_font, NSForegroundColorAttributeName:_ink};
    _values = [NSMutableArray new];
    if (pin) [_values addObject:@"1234"];
    else {
        NSArray *names = @[@"Studio", @"Personal", @"Work", @"Mail", @"Photos", @"Cloud", @"Projects"];
        for (int i = 0; i < 7; i++) {
            [_values addObjectsFromArray:@[names[i], @"DEMOEXAMPLE", i % 2 ? @"" : @"demo", i % 3 ? @"" : @"!"]];
        }
    }
    if (!custom || cell) {
        for (NSUInteger i = 0; i < _values.count; i++) {
            NSRect frame = NSInsetRect([self box:i], 6, 4);
            if (cell) {
                TextCellView *v = [[TextCellView alloc] initWithFrame:frame];
                v.attributes = _attributes;
                v.value = _values[i];
                v.first = !i;
                [self addSubview:v];
                if (!i) _first = v;
                continue;
            }
            Class kind = pin ? CountedPIN.class : CountedInput.class;
            NSTextField *f = [[kind alloc] initWithFrame:frame];
            f.tag = i;
            f.font = _font;
            f.textColor = _ink;
            // Keep the border, text inset and background identical in both tests.
            f.bezeled = NO;
            f.bordered = NO;
            f.drawsBackground = NO;
            f.usesSingleLineMode = YES;
            f.lineBreakMode = NSLineBreakByClipping;
            f.stringValue = _values[i];
            [self addSubview:f];
            if (!i) _first = f;
        }
    }
    return self;
}
- (void)step {
    // Alternate between appending one character and deleting it, in groups
    // of four. Update the model exactly once, independently of field type.
    NSString *prev = _values[0];
    NSString *next = _phase < 4
        ? [prev stringByAppendingFormat:@"%d", _phase + 5]
        : [prev substringToIndex:prev.length - 1];
    _phase = (_phase + 1) % 8;
    _values[0] = next;
    updates++;
    if (window.occlusionState & NSWindowOcclusionStateVisible) visibleUpdates++;
    if (cell) {
        ((TextCellView *)_first).value = next;
        _first.needsDisplay = YES;
    } else if (custom) [self setNeedsDisplayInRect:[self box:0]];
    else ((NSTextField *)_first).stringValue = next;
    // Caching the complete parent forces AppKit to draw *every* subview
    // even when the requested source rectangle only intersects the first.
    if (offscreen) [self.target cacheDisplayInRect:self.targetRect toBitmapImageRep:bitmap];
}
- (void)drawRect:(NSRect)dirty {
    parentPaints++;
    [_background setFill];
    NSRectFill(dirty);
    for (NSUInteger i = 0; i < _values.count; i++) {
        NSRect r = [self box:i];
        if (![self needsToDrawRect:r]) continue;
        NSBezierPath *p = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(r, .5, .5) xRadius:5 yRadius:5];
        [_fill setFill];
        [p fill];
        [_border setStroke];
        [p stroke];
        if (custom && !cell) {
            NSString *s = _values[i];
            if (pin) s = [@"" stringByPaddingToLength:s.length withString:@"•" startingAtIndex:0];
            [s drawInRect:NSInsetRect(r, 7, 4) withAttributes:_attributes];
            paints++;
            if (!i) firstPaints++;
        }
    }
}
@end

static void setTyping(BOOL active) {
    [timer invalidate];
    timer = nil;
    typing = active;
    if (active) {
        timer = [NSTimer scheduledTimerWithTimeInterval:.1 repeats:YES block:^(NSTimer *unused) {
            (void)unused;
            [(FieldsView *)window.contentView step];
        }];
    }
}

// A private screenshot renders just this view. Never read screen pixels or
// use capture to force paint events during measured intervals.
static void snapshot(NSString *path) {
    NSView *view = window.contentView;
    NSBitmapImageRep *rep = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
    [view cacheDisplayInRect:view.bounds toBitmapImageRep:rep];
    NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    if (![png writeToFile:path options:NSDataWritingWithoutOverwriting error:NULL]) exit(3);
}

static void handle(int sig, dispatch_block_t block) {
    static NSMutableArray *handlers;
    if (!handlers) handlers = [NSMutableArray new];
    signal(sig, SIG_IGN);
    dispatch_source_t source = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, sig, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(source, block);
    [handlers addObject:source];
    dispatch_resume(source);
}

int main(void) {
    @autoreleasepool {
        NSArray<NSString *> *args = NSProcessInfo.processInfo.arguments;
        custom = [args containsObject:@"--custom"];
        cell = [args containsObject:@"--cell"];
        if (cell && !custom) return 2;
        pin = [args containsObject:@"--pin"];
        offscreen = [args containsObject:@"--offscreen"];
        if (custom == [args containsObject:@"--native"]) return 2;
        [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        NSRect screen = NSScreen.mainScreen.visibleFrame;
        CGFloat width = pin ? 260 : MIN(680, floor((NSWidth(screen) - 44) / 2));
        CGFloat height = pin ? 44 : 236;
        CGFloat x = floor(NSMidX(screen)) + (custom ? 6 : -6 - width);
        CGFloat y = floor(NSMidY(screen) - height / 2);
        NSRect rect = NSMakeRect(x, y, width, height);
        window = [[FieldsWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskBorderless
                                                   backing:NSBackingStoreBuffered defer:NO];
        window.title = custom ? @"Custom fields" : @"Native fields";
        window.restorable = NO;
        window.releasedWhenClosed = NO;
        window.hasShadow = NO;
        window.contentView = [[FieldsView alloc] initWithFrame:NSMakeRect(0, 0, width, height)];
        window.ignoresMouseEvents = YES;
        if (offscreen) {
            FieldsView *v = (FieldsView *)window.contentView;
            [v layoutSubtreeIfNeeded];
            NSBitmapImageRep *initial = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
            [v cacheDisplayInRect:v.bounds toBitmapImageRep:initial];
            bitmap = [v.target bitmapImageRepForCachingDisplayInRect:v.targetRect];
            if (!bitmap || !firstPaints) return 4;
        } else {
            [window orderFrontRegardless];
            [window displayIfNeeded];
        }
        start = NSProcessInfo.processInfo.systemUptime;
        setTyping([args containsObject:@"--typing"]);
        handle(SIGUSR1, ^{ setTyping(!typing); report("toggle"); });
        handle(SIGUSR2, ^{ report("sample"); });
        handle(SIGTERM, ^{ report("finish"); [NSApp terminate:nil]; });
        [NSTimer scheduledTimerWithTimeInterval:5 repeats:YES block:^(NSTimer *t) {
            (void)t;
            report("sample");
        }];
        report("ready");
        NSUInteger i = [args indexOfObject:@"--snapshot"];
        if (i != NSNotFound && i + 1 < args.count) {
            NSString *path = args[i + 1];
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
                report("before_snapshot");
                snapshot(path);
                [NSApp terminate:nil];
            });
        }
        [NSApp run];
    }
    return 0;
}
