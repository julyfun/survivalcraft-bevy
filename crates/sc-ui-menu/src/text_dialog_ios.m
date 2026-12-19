#import <UIKit/UIKit.h>
#include <stdbool.h>

typedef void (*Completion)(uint64_t, const char *);

@interface SCTextOverlay : UIControl <UITextFieldDelegate>
@property(nonatomic, strong) UIView *bar;
@property(nonatomic, strong) UITextField *field;
@property(nonatomic) CGRect keyboardFrame;
@property(nonatomic) uint64_t session;
@property(nonatomic) Completion complete;
@end

static SCTextOverlay *active;

static UIWindow *keyWindow(void) {
    UIApplication *app = UIApplication.sharedApplication;
    if (@available(iOS 13.0, *)) {
        for (UIScene *scene in app.connectedScenes) {
            if (scene.activationState != UISceneActivationStateForegroundActive ||
                ![scene isKindOfClass:UIWindowScene.class]) continue;
            for (UIWindow *window in ((UIWindowScene *)scene).windows) {
                if (window.isKeyWindow) return window;
            }
        }
    }
    return app.keyWindow;
}

@implementation SCTextOverlay
- (void)layoutSubviews {
    [super layoutSubviews];
    UIEdgeInsets safe = self.safeAreaInsets;
    CGRect keyboard = [self convertRect:self.keyboardFrame fromCoordinateSpace:self.window.screen.coordinateSpace];
    CGFloat bottom = CGRectGetHeight(self.bounds) - safe.bottom;
    if (CGRectIntersectsRect(self.bounds, keyboard)) bottom = MIN(bottom, CGRectGetMinY(keyboard));
    self.bar.frame = CGRectMake(0, bottom - 52, CGRectGetWidth(self.bounds), 52);
    self.bar.layoutMargins = UIEdgeInsetsMake(6, safe.left + 12, 6, safe.right + 12);
}

- (void)keyboardChanged:(NSNotification *)note {
    NSDictionary *info = note.userInfo;
    self.keyboardFrame = [note.name isEqualToString:UIKeyboardWillHideNotification]
        ? CGRectZero : [info[UIKeyboardFrameEndUserInfoKey] CGRectValue];
    [self setNeedsLayout];
    [UIView animateWithDuration:[info[UIKeyboardAnimationDurationUserInfoKey] doubleValue]
                          delay:0
                        options:UIViewAnimationOptionBeginFromCurrentState |
                                ([info[UIKeyboardAnimationCurveUserInfoKey] unsignedIntegerValue] << 16)
                     animations:^{ [self layoutIfNeeded]; }
                     completion:nil];
}

- (void)finish:(NSString *)value {
    if (active != self) return;
    Completion callback = self.complete;
    uint64_t session = self.session;
    active = nil;
    [NSNotificationCenter.defaultCenter removeObserver:self];
    self.field.delegate = nil;
    [self.field resignFirstResponder];
    [self removeFromSuperview];
    if (callback) callback(session, value.UTF8String);
}

- (void)cancel { [self finish:nil]; }
- (void)confirm {
    [self.field unmarkText];
    [self finish:self.field.text ?: @""];
}
- (BOOL)textFieldShouldReturn:(UITextField *)field {
    if (!field.markedTextRange) [self confirm];
    return NO;
}
- (void)textFieldDidEndEditing:(UITextField *)field { [self cancel]; }
- (BOOL)accessibilityPerformEscape { [self cancel]; return YES; }

- (void)showIn:(UIWindow *)window label:(NSString *)label value:(NSString *)value
      password:(BOOL)password ok:(NSString *)ok {
    self.frame = window.bounds;
    self.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    self.backgroundColor = [UIColor colorWithWhite:0 alpha:0.38];
    [self addTarget:self action:@selector(cancel) forControlEvents:UIControlEventTouchUpInside];
    [window addSubview:self];

    self.field = [UITextField new];
    self.field.delegate = self;
    self.field.placeholder = label;
    self.field.borderStyle = UITextBorderStyleRoundedRect;
    self.field.secureTextEntry = password;
    self.field.returnKeyType = UIReturnKeyDone;
    self.field.text = value;
    UIButton *button = [UIButton buttonWithType:UIButtonTypeSystem];
    [button setTitle:ok forState:UIControlStateNormal];
    [button addTarget:self action:@selector(confirm) forControlEvents:UIControlEventTouchUpInside];
    [button setContentHuggingPriority:UILayoutPriorityRequired forAxis:UILayoutConstraintAxisHorizontal];
    UIStackView *bar = [[UIStackView alloc] initWithArrangedSubviews:@[self.field, button]];
    if (@available(iOS 13.0, *)) bar.backgroundColor = UIColor.systemBackgroundColor;
    else bar.backgroundColor = UIColor.whiteColor;
    bar.spacing = 12;
    bar.layoutMarginsRelativeArrangement = YES;
    bar.insetsLayoutMarginsFromSafeArea = NO;
    self.bar = bar;
    [self addSubview:bar];
    [self layoutIfNeeded];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSString *name in @[UIKeyboardWillChangeFrameNotification, UIKeyboardWillHideNotification]) {
        [center addObserver:self selector:@selector(keyboardChanged:) name:name object:nil];
    }
    if (![self.field becomeFirstResponder]) {
        [self cancel];
        return;
    }
    UITextPosition *end = self.field.endOfDocument;
    self.field.selectedTextRange = [self.field textRangeFromPosition:end toPosition:end];
}
@end

void sc_text_open(uint64_t session, const char *label, const char *value, bool password,
                  const char *ok, Completion complete) {
    NSString *title = @(label), *initial = @(value), *confirm = @(ok);
    dispatch_async(dispatch_get_main_queue(), ^{
        UIWindow *window = keyWindow();
        if (!window) {
            complete(session, NULL);
            return;
        }
        active = [SCTextOverlay new];
        active.session = session;
        active.complete = complete;
        [active showIn:window label:title value:initial password:password ok:confirm];
    });
}

void sc_text_dismiss(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        active.complete = NULL;
        [active cancel];
    });
}

void sc_copy_text(const char *text) {
    NSString *value = text ? @(text) : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        UIPasteboard.generalPasteboard.string = value;
    });
}
