#import <UIKit/UIKit.h>

@interface HTReaderChrome : UIView
@property(nonatomic, strong) UIButton *back;
@property(nonatomic, strong) UIButton *menu;
@end

extern void ht_reader_chrome_action(int action);

@implementation HTReaderChrome
- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    UIView *target = [super hitTest:point withEvent:event];
    return target == self ? nil : target;
}
@end

static UIButton *makeButton(NSString *symbol, NSString *label, int action) {
    UIButtonConfiguration *config = nil;
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 260000
    if (@available(iOS 26.0, *)) config = [UIButtonConfiguration glassButtonConfiguration];
#endif
    if (!config) config = [UIButtonConfiguration tintedButtonConfiguration];
    config.image = [UIImage systemImageNamed:symbol];
    config.cornerStyle = UIButtonConfigurationCornerStyleCapsule;
    config.contentInsets = NSDirectionalEdgeInsetsZero;
    UIButton *button = [UIButton buttonWithConfiguration:config];
    button.accessibilityLabel = label;
    button.translatesAutoresizingMaskIntoConstraints = NO;
    [button addAction:[UIAction actionWithHandler:^(__kindof UIAction *unused) {
        ht_reader_chrome_action(action);
    }] forControlEvents:UIControlEventTouchUpInside];
    return button;
}

void ht_reader_update_chrome(void *rawView, bool nested, bool menuOpen, bool dark) {
    UIView *view = (__bridge UIView *)rawView;
    HTReaderChrome *chrome = nil;
    for (UIView *subview in view.subviews) {
        if ([subview isKindOfClass:HTReaderChrome.class]) { chrome = (HTReaderChrome *)subview; break; }
    }
    if (!chrome) {
        chrome = [HTReaderChrome new];
        chrome.translatesAutoresizingMaskIntoConstraints = NO;
        [view addSubview:chrome];
        chrome.back = makeButton(@"chevron.backward", @"Quay lại", 0);
        chrome.menu = makeButton(@"line.3.horizontal", @"Mở menu", 1);
        [chrome addSubview:chrome.back];
        [chrome addSubview:chrome.menu];
        UILayoutGuide *safe = view.safeAreaLayoutGuide;
        [NSLayoutConstraint activateConstraints:@[
            [chrome.topAnchor constraintEqualToAnchor:safe.topAnchor],
            [chrome.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor],
            [chrome.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor],
            [chrome.heightAnchor constraintEqualToConstant:56],
            [chrome.back.leadingAnchor constraintEqualToAnchor:chrome.leadingAnchor constant:16],
            [chrome.menu.trailingAnchor constraintEqualToAnchor:chrome.trailingAnchor constant:-16],
            [chrome.back.centerYAnchor constraintEqualToAnchor:chrome.centerYAnchor],
            [chrome.menu.centerYAnchor constraintEqualToAnchor:chrome.centerYAnchor],
            [chrome.back.widthAnchor constraintEqualToConstant:48],
            [chrome.back.heightAnchor constraintEqualToConstant:48],
            [chrome.menu.widthAnchor constraintEqualToConstant:48],
            [chrome.menu.heightAnchor constraintEqualToConstant:48],
        ]];
    }
    chrome.overrideUserInterfaceStyle = dark ? UIUserInterfaceStyleDark : UIUserInterfaceStyleLight;
    chrome.back.hidden = !nested;
    chrome.menu.hidden = nested;
    NSString *label = menuOpen ? @"Đóng menu" : @"Mở menu";
    if (![chrome.menu.accessibilityLabel isEqualToString:label]) {
        UIButtonConfiguration *config = chrome.menu.configuration;
        config.image = [UIImage systemImageNamed:menuOpen ? @"xmark" : @"line.3.horizontal"];
        chrome.menu.configuration = config;
        chrome.menu.accessibilityLabel = label;
    }
}
