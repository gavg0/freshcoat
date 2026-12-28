// The private interfaces of macOS the extension speaks. Declarations only: the classes behind them come from
// WallpaperExtensionKit.framework, which is loaded while running. Signatures as of macOS 27.4, after LiveWall and Phosphene (NOTICE.md).

#import <Foundation/Foundation.h>
#import <QuartzCore/QuartzCore.h>
#import <bsm/libbsm.h>
#import <notify.h>
#import <objc/runtime.h>

@interface NSXPCConnection (FreshcoatCaller)
@property (nonatomic, readonly) audit_token_t auditToken;
@end

@interface CAContext : NSObject
@property (readonly) unsigned int contextId;
@property (retain) CALayer *_Nullable layer;
+ (CAContext *_Nullable)remoteContextWithOptions:(NSDictionary *_Nullable)options;
- (void)invalidate;
@end

typedef void (^FreshcoatReply)(NSError *_Nullable);
typedef void (^FreshcoatAnswer)(id _Nullable, NSError *_Nullable);

@protocol WallpaperExtensionProxyXPCProtocol <NSObject>
- (void)pingWithId:(id _Nullable)anId;
- (void)updateSettingsViewModels:(id _Nullable)models reply:(FreshcoatReply _Nonnull)reply;
- (void)requestReadOnlyAccessTo:(id _Nullable)url reply:(FreshcoatAnswer _Nonnull)reply;
- (void)invalidateSnapshotsWithReply:(FreshcoatReply _Nonnull)reply;
@end

// Everything but the one method whose shape differs between versions of macOS.
@protocol FreshcoatAgentCalls <NSObject>
- (void)acquireWithId:(id _Nullable)anId request:(id _Nullable)request reply:(FreshcoatAnswer _Nonnull)reply;
- (void)updateWithId:(id _Nullable)anId request:(id _Nullable)request reply:(FreshcoatReply _Nonnull)reply;
- (void)invalidateWithId:(id _Nullable)anId reply:(FreshcoatReply _Nonnull)reply;
- (void)snapshotWithId:(id _Nullable)anId reply:(FreshcoatAnswer _Nonnull)reply;

- (void)provideSettingsViewModelsWithContentTypes:(id _Nullable)types reply:(FreshcoatAnswer _Nonnull)reply;

- (void)addChoiceRequestWithChoiceRequest:(id _Nullable)request onBehalfOfProcess:(id _Nullable)process reply:(FreshcoatAnswer _Nonnull)reply;
- (void)removeChoiceRequestWithChoiceRequest:(id _Nullable)request reply:(FreshcoatReply _Nonnull)reply;
- (void)selectedChoicesDidChangeFor:(id _Nullable)choices reply:(FreshcoatReply _Nonnull)reply;
- (void)restoreSelectedChoicesFor:(id _Nullable)choices reply:(FreshcoatReply _Nonnull)reply;
- (void)invokeContextMenuActionWithMenuItemID:(id _Nullable)menuItem groupItemID:(id _Nullable)groupItem reply:(FreshcoatReply _Nonnull)reply;

- (NSProgress *_Nullable)downloadWithChoiceID:(id _Nullable)choice reply:(FreshcoatReply _Nonnull)reply;
- (void)pauseDownloadFor:(id _Nullable)choice reply:(FreshcoatReply _Nonnull)reply;
- (void)cancelDownloadFor:(id _Nullable)choice reply:(FreshcoatReply _Nonnull)reply;
- (void)resumeDownloadFor:(id _Nullable)choice reply:(FreshcoatReply _Nonnull)reply;
- (void)removeDownloadFor:(id _Nullable)choice reply:(FreshcoatReply _Nonnull)reply;

- (void)migrateSelectedChoiceFor:(id _Nullable)choice reply:(FreshcoatAnswer _Nonnull)reply;
- (void)migrateFrom:(id _Nullable)from to:(id _Nullable)to reply:(FreshcoatReply _Nonnull)reply;

- (void)skipShuffledContentWithId:(id _Nullable)anId reply:(FreshcoatReply _Nonnull)reply;
- (void)canSkipShuffledContentWithId:(id _Nullable)anId reply:(void (^_Nonnull)(BOOL, NSError *_Nullable))reply;

- (void)handleDebugRequestFor:(id _Nullable)request reply:(FreshcoatAnswer _Nonnull)reply;
- (void)handleNotificationWithNamed:(id _Nullable)name reply:(FreshcoatReply _Nonnull)reply;
@end

// NSXPC drops the whole connection when a reply block isn't encoded as the other side expects, so there is one protocol for each shape.
@protocol WallpaperExtensionXPCProtocol <FreshcoatAgentCalls>
- (void)isChoiceDownloadedWith:(id _Nullable)choice reply:(void (^_Nonnull)(NSNumber *_Nullable, NSError *_Nullable))reply;
@end

@protocol FreshcoatOlderAgentCalls <FreshcoatAgentCalls>
- (void)isChoiceDownloadedWith:(id _Nullable)choice reply:(void (^_Nonnull)(BOOL, NSError *_Nullable))reply;
@end
