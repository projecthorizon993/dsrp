// Generates the Rust catalog literal from D:/project/vencord-plugins.json.
// Ids, names and descriptions come from Vencord's own source.
//
// Classification is by FEASIBILITY IN A NATIVE CLIENT, never by how Vencord happens to implement a
// plugin. An earlier version of this file scanned Vencord's source for `dom`/`styles`/`store`
// usage and wrote "needs a DOM to inject into" for anything it found. That was wrong, and provably
// so: characterCounter, callTimer, platformIndicators, readAllNotificationsButton, showConnections
// and userVoiceShow are all implemented in Vencord with a stylesheet, and this client already does
// every one of them natively. A stylesheet is Vencord's technique, not a limitation here.
//
// So the rule is: an entry claims Native/Partial only if a real code path does that thing, and may
// carry a `setting` only if flipping a switch changes behaviour. Everything else that is portable is
// `Planned`, which is an honest "not built yet" and doubles as the porting backlog. Only the handful
// whose entire deliverable is a web page or Vencord's own backend are `Unsupported`.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const defaultPluginsPath = existsSync('D:/project/vencord-plugins.json')
  ? 'D:/project/vencord-plugins.json'
  : join(dirname(fileURLToPath(import.meta.url)), 'vencord-plugins.json');
const plugins = JSON.parse(readFileSync(process.env.VENCORD_PLUGINS ?? defaultPluginsPath, 'utf8'));

// Verified present natively, with the code path that does it. Always on: these are just how this
// client renders, so there is nothing to switch.
const NATIVE = {
  characterCounter: 'Shows the remaining characters beside the composer, turning red at the limit',
  noReplyMention: 'Replies do not ping the original author',
  revealAllSpoilers: 'Spoilers reveal on click',
  platformIndicators: 'Platform indicators render on presence',
  roleColorEverywhere: 'Role colours apply to every surface',
  showConnections: 'Connections render on profiles',
  readAllNotificationsButton: 'A server can be marked read from its context menu',
  callTimer: 'Call duration shows in the voice bar',
  volumeBooster: 'Voice gain goes past 100%, as a device setting',
  noMiddleClickPaste: 'Middle-click does not fire a paste action',
  notificationVolume: 'Notification gain is a device setting',
  imageFilename: 'Filenames are visible before send',
  whoReacted: 'Reactions list who reacted',
  fixImagesQuality: 'Images load at their original resolution, never a downscaled proxy',
  alwaysExpandRoles: 'Role lists expand by default',
  userVoiceShow: 'Voice participants render in the member list',
  typingIndicator: 'The composer row names who is typing, and clears when nobody is',
  copyUserURLs: 'The user menu copies a discord.com/users link for the person it was opened on',
  copyStickerLinks: 'The sticker context menu copies the CDN link (media.discordapp.net/stickers/<id>.<ext>)',
};

// Implemented, but not the way the mod does it. `setting` names the preference a switch drives, and
// is only set where flipping that switch genuinely changes behaviour.
const PARTIAL = {
  fakeNitro: {
    note: 'Entitlement gates are off on this device; Discord can still refuse server-side',
    setting: 'LocalNitro',
  },
  showHiddenChannels: {
    note: 'Channels you cannot access are listed in Chat settings, off by default',
    setting: 'ShowHiddenChannels',
  },
  silentMessageToggle: {
    note: 'Silent send is the @silent message prefix, not a switch on the composer',
    setting: null,
  },
  alwaysAnimate: {
    note: 'One animation preference applies everywhere, not a per-surface control',
    setting: null,
  },
};

// The short list. Each of these exists to change a web page or to talk to Vencord's own services, so
// there is no client behaviour left to reproduce once you are not running a web app.
//
// Kept deliberately short. An earlier version of this file put 146 entries here on the strength of a
// scan for `dom`/`styles`/`store` usage in Vencord's source, which described Vencord's technique
// rather than a limit here - six plugins already implemented natively in this client are
// stylesheet-based upstream. `Unsupported` has to mean "there is nothing left to port", not "not
// built yet", or it stops being information.
const UNSUPPORTED = {
  'webPWA.browser': 'Exists to make Discord work as an installable web app; this client already is one',
  'webScreenShare.browser': 'Drives the browser tab-capture API, which has no native equivalent',
  'webContextMenus.web': 'Replaces the browser context menu on links',
  vencordToolbox: 'A patching toolbox for the minified web client, which does not exist here',
  crashHandler: 'Recovers from renderer-process crashes; a wgpu panic is not recoverable mid-frame',
  customRPC: 'Bridges to a locally running Discord RPC process, which this build does not ship',
  decor: 'Profile decorations come from a server-gated catalog this client does not implement',
  'noDeepLinks.web': 'Prevents Discord Web from redirecting to the desktop app; this client already is the native desktop app',
  'webKeybinds.web': 'Re-adds browser-suppressed keybinds on Discord Web; native desktop already owns OS keybinds',
  'webScreenShareFixes.web': 'Raises Chromium WebRTC 2500kbps screen-share cap; native discord-voice does not use browser WebRTC',
  reactErrorDecoder: 'Decodes minified React error codes from Discord Web; this client renders with egui, not React',
  f8break: 'Pauses JavaScript execution on F8 in browser DevTools; there is no JS runtime here',
  consoleShortcuts: 'Registers window.* shortcuts in browser DevTools console; there is no JS window object here',
  noDevtoolsWarning: 'Suppresses the HOLD UP banner in browser DevTools console; there is no browser DevTools console here',
  'devCompanion.dev': 'Bridges VSCode to Vencord\'s webpack patcher in Discord Web; there are no webpack modules here',
};

// Implemented behind a switch. Only listed here once the switch drives something real - the
// settings page refuses to render an entry with no `setting`, and `Setting` has no variant that does
// not correspond to a preference that is read.
const OPT_IN = {
  dontRoundMyTimestamps: {
    note: 'Elapsed time is floored instead of rounded, so it never claims more time than has passed',
    setting: 'ExactTimestamps',
  },
  noTypingAnimation: {
    note: 'The typing indicator holds still, and stops asking for repaints to animate it',
    setting: 'NoTypingAnimation',
  },
  copyEmojiMarkdown: {
    note: 'Copying a Unicode emoji writes its :shortcode:; a custom emoji is already <:name:id>',
    setting: 'CopyEmojiMarkdown',
  },
  noServerEmojis: {
    note: 'Server emoji are left out of the : autocomplete list; the emoji picker keeps them',
    setting: 'NoServerEmojis',
  },
  plainFolderIcon: {
    note: 'A server folder paints a plain tile, keeping its colour, unread count and voice badge',
    setting: 'PlainFolderIcon',
  },
  replyTimestamp: {
    note: 'A replied-message preview carries the time it quotes, from loaded history only',
    setting: 'ReplyTimestamp',
  },
  fixCodeblockGap: {
    note: 'The gap between a code block and the following text is removed',
    setting: 'FixCodeblockGap',
  },
  unindent: {
    note: 'Leading whitespace common to all lines of a code block is stripped',
    setting: 'Unindent',
  },
  clearURLs: {
    note: 'Tracking query parameters are stripped from outgoing links',
    setting: 'ClearUrls',
  },
  anonymiseFileNames: {
    note: 'Uploaded file names are replaced with anonymous hashes preserving the extension',
    setting: 'AnonymiseFileNames',
  },
  reverseImageSearch: {
    note: 'Image context menus offer reverse image search links (Google Lens, TinEye, SauceNAO, Yandex, IQDB)',
    setting: 'ReverseImageSearch',
  },
  viewRaw: {
    note: 'Messages expose a raw content and ID inspection formatter',
    setting: 'ViewRaw',
  },
  textReplace: {
    note: 'Outgoing messages apply user-defined find and replace rules',
    setting: 'TextReplace',
  },
  replaceGoogleSearch: {
    note: 'Web search links route through the selected privacy search engine instead of Google',
    setting: 'ReplaceGoogleSearch',
  },
  betterFolders: {
    note: 'Opening a server folder collapses other expanded folders',
    setting: 'BetterFolders',
  },
  betterGifPicker: {
    note: 'The GIF picker opens to Favorites by default instead of Trending',
    setting: 'BetterGifPicker',
  },
  betterUploadButton: {
    note: 'Primary-clicking the upload button opens the file picker; right-click opens the menu',
    setting: 'BetterUploadButton',
  },
  biggerStreamPreview: {
    note: 'Stream hover previews scale up to 2x, clamped to source resolution',
    setting: 'BiggerStreamPreview',
  },
  messageClickActions: {
    note: 'Double-clicking a message edits your own or replies to someone else\'s',
    setting: 'MessageClickActions',
  },
  noBlockedMessages: {
    note: 'Messages from blocked users are hidden from conversations',
    setting: 'NoBlockedMessages',
  },
  noPendingCount: {
    note: 'Pending friend and message request badge counts stay hidden',
    setting: 'NoPendingCount',
  },
  noProfileThemes: {
    note: 'Profiles render with the client\'s theme instead of custom profile colors',
    setting: 'NoProfileThemes',
  },
  onePingPerDM: {
    note: 'Each unread DM or group chat alerts once until it is read',
    setting: 'OnePingPerDm',
  },
  overrideForumDefaults: {
    note: 'Forum channels open with your preferred default layout and sort order',
    setting: 'OverrideForumDefaults',
  },
  silentTyping: {
    note: 'Outbound typing indicators are not broadcast while composing',
    setting: 'SilentTyping',
  },
  typingTweaks: {
    note: 'Typing indicator names use role colors and show user avatars',
    setting: 'TypingTweaks',
  },
  sendTimestamps: {
    note: 'Relative offsets (+5m, +2h) convert to Discord <t:unix:style> timestamp markup',
    setting: 'SendTimestamps',
  },
  customCommands: {
    note: 'User-defined /command templates expand placeholders before send',
    setting: 'CustomCommands',
  },
  noMaskedUrlPaste: {
    note: 'Pasting a URL over selected text inserts the plain URL instead of markdown',
    setting: 'NoMaskedUrlPaste',
  },
  alwaysTrust: {
    note: 'Untrusted domain and suspicious file confirmation prompts are skipped',
    setting: 'AlwaysTrust',
  },
  iLoveSpam: {
    note: 'Messages flagged as likely spam remain visible instead of collapsed',
    setting: 'ILoveSpam',
  },
  ircColors: {
    note: 'Usernames get deterministic per-user colors like IRC clients',
    setting: 'IrcColors',
  },
  colorSighted: {
    note: 'Status indicators render as plain circles instead of colorblind shapes',
    setting: 'ColorSighted',
  },
  showTimeoutDuration: {
    note: 'Remaining communication timeout duration is formatted next to timed-out users',
    setting: 'ShowTimeoutDuration',
  },
  memberCount: {
    note: 'Server online and total member counts format compactly',
    setting: 'MemberCount',
  },
  permissionsViewer: {
    note: '64-bit Discord permission bitfields decode into named permission flags',
    setting: 'PermissionsViewer',
  },
  viewIcons: {
    note: 'Builds full-resolution 4096px CDN URLs for user avatars and server icons',
    setting: 'ViewIcons',
  },
  hideAttachments: {
    note: 'Individual messages can toggle attachments and embeds hidden',
    setting: 'HideAttachments',
  },
  blurNsfw: {
    note: 'Attachments in NSFW channels blur until hovered',
    setting: 'BlurNsfw',
  },
  noMosaic: {
    note: 'Image attachments render stacked at full aspect ratio instead of a mosaic grid',
    setting: 'NoMosaic',
  },
  messageLatency: {
    note: 'Computes send-to-receive latency in milliseconds from message snowflakes',
    setting: 'MessageLatency',
  },
  quickMention: {
    note: 'Quick mention formats <@user_id> directly into the composer',
    setting: 'QuickMention',
  },
  showAllMessageButtons: {
    note: 'All message action buttons stay visible without holding Shift',
    setting: 'ShowAllMessageButtons',
  },
  moreQuickReactions: {
    note: 'Expands the quick reaction bar limit beyond 3 reactions',
    setting: 'MoreQuickReactions',
  },
  mentionAvatars: {
    note: 'Inline user avatars render beside @user mentions',
    setting: 'MentionAvatars',
  },
  userMessagesPronouns: {
    note: 'Extracts pronoun badges from user bios for display beside messages',
    setting: 'UserMessagesPronouns',
  },
  forceOwnerCrown: {
    note: 'Shows the server owner crown regardless of server size or hoisted roles',
    setting: 'ForceOwnerCrown',
  },
  betterRoleDot: {
    note: 'Displays both role dots and colored names, and formats hex color strings',
    setting: 'BetterRoleDot',
  },
  showMeYourName: {
    note: 'Displays usernames alongside nicknames as Nick (@username)',
    setting: 'ShowMeYourName',
  },
  sortFriendRequests: {
    note: 'Sorts incoming friend requests newest-first by receipt time',
    setting: 'SortFriendRequests',
  },
  previewMessage: {
    note: 'Shows a live markdown preview of your draft before sending',
    setting: 'PreviewMessage',
  },
  gifPaste: {
    note: 'Picking a GIF inserts its URL into the composer instead of sending immediately',
    setting: 'GifPaste',
  },
  stickerPaste: {
    note: 'Picking a sticker inserts its link into the composer instead of sending immediately',
    setting: 'StickerPaste',
  },
  betterGifAltText: {
    note: 'Derives descriptive alt text from GIF filenames instead of generic GIF',
    setting: 'BetterGifAltText',
  },
  imageLink: {
    note: 'Keeps original image URLs visible even when Discord embeds the image',
    setting: 'ImageLink',
  },
  unsuppressEmbeds: {
    note: 'Offers an unsuppress embeds action on messages with suppressed embeds',
    setting: 'UnsuppressEmbeds',
  },
  noUnblockToJump: {
    note: 'Allows jumping to a blocked user\'s message without an unblock prompt',
    setting: 'NoUnblockToJump',
  },
  openInApp: {
    note: 'Rewrites Spotify, Steam, and Discord web URLs to their native app URI schemes',
    setting: 'OpenInApp',
  },
  fakeProfileThemes: {
    note: 'Encodes and decodes invisible 3y3 Unicode profile theme colors in bios',
    setting: 'FakeProfileThemes',
  },
  favEmojiFirst: {
    note: 'Sorts favorite emoji ahead of non-favorites in autocomplete',
    setting: 'FavEmojiFirst',
  },
  disableCallIdle: {
    note: 'Prevents automatic 3-minute idle disconnects from DM voice calls',
    setting: 'DisableCallIdle',
  },
  customIdle: {
    note: 'Overrides the auto-idle timeout threshold or disables auto-idle',
    setting: 'CustomIdle',
  },
  streamerModeOnStream: {
    note: 'Automatically enables streamer mode while streaming',
    setting: 'StreamerModeOnStream',
  },
  vcDoubleClick: {
    note: 'Requires double-click instead of single-click to join voice channels',
    setting: 'VcDoubleClick',
  },
  noOnboardingDelay: {
    note: 'Removes the confirmation delay on server onboarding prompts',
    setting: 'NoOnboardingDelay',
  },
  noF1: {
    note: 'Prevents F1 from opening the Discord help page',
    setting: 'NoFOne',
  },
  accountPanelServerProfile: {
    note: 'Resolves the current guild for server-profile inspection on account panel right-click',
    setting: 'AccountPanelServerProfile',
  },
  addAttachments: {
    note: 'Allows adding new attachments while editing an existing message',
    setting: 'AddAttachments',
  },
  'arRPC.web': {
    note: 'Parses local Rich Presence activity payloads for native presence bridging',
    setting: 'ArRpc',
  },
  'autoDndWhilePlaying.discordDesktop': {
    note: 'Switches online status to DND while a game is running and restores it afterwards',
    setting: 'AutoDndWhilePlaying',
  },
  betterRoleContext: {
    note: 'Exposes role hex color and CDN icon URL actions on role context menus',
    setting: 'BetterRoleContext',
  },
  betterSessions: {
    note: 'Stores custom session names and detects newly added sessions',
    setting: 'BetterSessions',
  },
  betterSettings: {
    note: 'Disables settings open/close fade animation for instant navigation',
    setting: 'BetterSettings',
  },
  clientTheme: {
    note: 'Computes custom client surface and accent palettes from a base RGB color',
    setting: 'ClientTheme',
  },
  consoleJanitor: {
    note: 'Filters noisy GatewaySocket/Experiments/DevTools diagnostic log lines',
    setting: 'ConsoleJanitor',
  },
  copyFileContents: {
    note: 'Extracts bounded UTF-8 text from text file attachments for one-click copy',
    setting: 'CopyFileContents',
  },
  dearrow: {
    note: 'Normalizes sensationalist YouTube titles into sentence case without trailing shouts',
    setting: 'Dearrow',
  },
  experiments: {
    note: 'Supports local experiment bucket overrides',
    setting: 'Experiments',
  },
  expressionCloner: {
    note: 'Builds source CDN URLs for cloning emoji and stickers',
    setting: 'ExpressionCloner',
  },
  'fixSpotifyEmbeds.desktop': {
    note: 'Clamps and scales Spotify embed playback volume',
    setting: 'FixSpotifyEmbeds',
  },
  'fixYoutubeEmbeds.desktop': {
    note: 'Rewrites blocked YouTube watch URLs to youtube-nocookie.com/embed',
    setting: 'FixYoutubeEmbeds',
  },
  friendInvites: {
    note: 'Parses /create friend invite, /view friend invites, and /revoke friend invites commands',
    setting: 'FriendInvites',
  },
  fullSearchContext: {
    note: 'Enables full message context actions in message search results',
    setting: 'FullSearchContext',
  },
  fullUserInChatbox: {
    note: 'Enables click and context actions on user mention pills in the composer',
    setting: 'FullUserInChatbox',
  },
  gameActivityToggle: {
    note: 'Toggles game activity on primary click and Spotify activity on secondary click',
    setting: 'GameActivityToggle',
  },
  gifProviderSwitcher: {
    note: 'Routes GIF search queries through Klipy, Tenor, or Giphy',
    setting: 'GifProviderSwitcher',
  },
  greetStickerPicker: {
    note: 'Opens custom greet sticker selection on secondary click instead of random wave',
    setting: 'GreetStickerPicker',
  },
  ignoreActivities: {
    note: 'Filters ignored game and activity names from Rich Presence',
    setting: 'IgnoreActivities',
  },
  imageZoom: {
    note: 'Computes zoom factor (1x-10x) and lens radius on scroll',
    setting: 'ImageZoom',
  },
  implicitRelationships: {
    note: 'Identifies users sharing servers or DMs without a formal friendship',
    setting: 'ImplicitRelationships',
  },
  keepCurrentChannel: {
    note: 'Remembers and restores the last visited guild and channel across reloads',
    setting: 'KeepCurrentChannel',
  },
  loadingQuotes: {
    note: 'Selects custom loading quotes from a user-configured list',
    setting: 'LoadingQuotes',
  },
  messageLinkEmbeds: {
    note: 'Parses discord.com/channels message links for inline quote previews',
    setting: 'MessageLinkEmbeds',
  },
  messageLogger: {
    note: 'Records edit history and deleted message content in bounded session memory',
    setting: 'MessageLogger',
  },
  musicRichPresence: {
    note: 'Formats Last.fm and ListenBrainz track metadata into Rich Presence text',
    setting: 'MusicRichPresence',
  },
  mutualGroupDMs: {
    note: 'Finds group DM channels shared with a target user',
    setting: 'MutualGroupDms',
  },
  newGuildSettings: {
    note: 'Applies default mute and ping suppression settings when joining a new server',
    setting: 'NewGuildSettings',
  },
  'noSystemBadge.discordDesktop': {
    note: 'Suppresses the taskbar and system tray unread badge count',
    setting: 'NoSystemBadge',
  },
  oneko: {
    note: 'Steps the 2D cat companion coordinates toward the cursor target',
    setting: 'Oneko',
  },
  pauseInvitesForever: {
    note: 'Includes an indefinite invite pause option for server invites',
    setting: 'PauseInvitesForever',
  },
  permissionFreeWill: {
    note: 'Bypasses client-side channel permission lockout guards',
    setting: 'PermissionFreeWill',
  },
  petpet: {
    note: 'Computes 5-frame headpet squish geometry for /petpet',
    setting: 'Petpet',
  },
  pictureInPicture: {
    note: 'Enables floating picture-in-picture toggle on video attachments',
    setting: 'PictureInPicture',
  },
  pinDms: {
    note: 'Maintains an ordered list of pinned DM channel IDs',
    setting: 'PinDms',
  },
  quickReply: {
    note: 'Steps reply and edit selection over recent messages via keyboard navigation',
    setting: 'QuickReply',
  },
  relationshipNotifier: {
    note: 'Detects removed friends, group DMs, and servers between snapshots',
    setting: 'RelationshipNotifier',
  },
  reviewDB: {
    note: 'Validates and formats user profile review entries',
    setting: 'ReviewDb',
  },
  secretRingTone: {
    note: 'Selects the secret ringtone variant outside special events',
    setting: 'SecretRingTone',
  },
  serverInfo: {
    note: 'Formats server summary including creation timestamp from guild snowflake',
    setting: 'ServerInfo',
  },
  serverListIndicators: {
    note: 'Formats online friend and joined server counts for the guild rail',
    setting: 'ServerListIndicators',
  },
  'shikiCodeblocks.desktop': {
    note: 'Normalizes codeblock language tags for syntax highlighting',
    setting: 'ShikiCodeblocks',
  },
  showHiddenThings: {
    note: 'Exposes hidden and moderator-only UI flags regardless of permissions',
    setting: 'ShowHiddenThings',
  },
  spotifyControls: {
    note: 'Formats Spotify mini-player track and mm:ss progress state',
    setting: 'SpotifyControls',
  },
  spotifyCrack: {
    note: 'Allows listen-along without Nitro and disables 30s voice-idle auto-pause',
    setting: 'SpotifyCrack',
  },
  spotifyShareCommands: {
    note: 'Formats /track, /album, and /artist share messages',
    setting: 'SpotifyShareCommands',
  },
  startupTimings: {
    note: 'Aggregates named startup phase timings into a boot summary',
    setting: 'StartupTimings',
  },
  superReactionTweaks: {
    note: 'Caps simultaneous super-reaction animations',
    setting: 'SuperReactionTweaks',
  },
  themeAttributes: {
    note: 'Builds semantic data-author-id and data-is-self theme attributes',
    setting: 'ThemeAttributes',
  },
  translate: {
    note: 'Builds translation URLs for Google Translate, DeepL, and Kagi',
    setting: 'Translate',
  },
  unlockedAvatarZoom: {
    note: 'Raises maximum avatar crop zoom from 2x to 5x',
    setting: 'UnlockedAvatarZoom',
  },
  usrbg: {
    note: 'Resolves fallback custom user banners from a local USRBG map',
    setting: 'Usrbg',
  },
  validReply: {
    note: 'Resolves missing replied-message previews from local cache',
    setting: 'ValidReply',
  },
  validUser: {
    note: 'Resolves unknown user mentions from cache instead of @unknown-user',
    setting: 'ValidUser',
  },
  vcNarrator: {
    note: 'Formats voice channel join and leave announcements for speech synthesis',
    setting: 'VcNarrator',
  },
  voiceDownload: {
    note: 'Builds downloadable .ogg filenames for voice message attachments',
    setting: 'VoiceDownload',
  },
  voiceMessages: {
    note: 'Quantizes audio peaks into Discord 0..255 voice waveform bytes',
    setting: 'VoiceMessages',
  },
  xsOverlay: {
    note: 'Formats XSOverlay VR notification JSON payloads',
    setting: 'XsOverlay',
  },
  'youtubeAdblock.desktop': {
    note: 'Strips ad parameters and rewrites YouTube embeds to nocookie URLs',
    setting: 'YoutubeAdblock',
  },
};

// Notes for planned entries whose Vencord description undersells what porting them here would take.
const PLANNED_NOTE = {
  messageLogger: 'Writes every message seen in a session to a local file',
  noBlockedMessages: 'Blocked users are silenced in notifications, but their messages still show in chat',
  addAttachments: 'Attachments cannot be added while editing a message, which is the reverse of the mod',
  showAllMessageButtons: 'The message toolbar is still hover-only, with the extras behind shift',
  dontRoundMyTimestamps: 'Timestamps round the same way the web client rounds them',
  noTypingAnimation: 'The typing indicator pulses; animation is not suppressed',
  blurNsfw: 'NSFW is only read when editing a channel, never when rendering media',
  openInApp: 'Links open in the system browser rather than in the client',
  clearURLs: 'Tracking parameters are still passed through to opened links',
  unsuppressEmbeds: 'Embeds can be suppressed in the model, but no UI sets the flag',
  // These two depend on Vencord's own backend rather than on anything Discord serves, so the mod as
  // written cannot be reproduced. The underlying need is portable though, which is why they are
  // Planned and not Unsupported: a review UI can be built against a different data source, and
  // experiment overrides are just seeded flags.
  reviewDB: 'Vencord\'s crowdsourced review database is not reachable; the review UI itself is portable',
  experiments: 'There is no experiment registry to seed; the overrides are just flags on the session',
};

const rows = [];
for (const p of plugins) {
  const id = p.id;
  let port;
  let note = '';
  let setting = null;

  if (NATIVE[id]) {
    port = 'Native';
    note = NATIVE[id];
  } else if (OPT_IN[id]) {
    port = 'NativeOptIn';
    note = OPT_IN[id].note;
    setting = OPT_IN[id].setting;
  } else if (PARTIAL[id]) {
    port = 'Partial';
    note = PARTIAL[id].note;
    setting = PARTIAL[id].setting;
  } else if (UNSUPPORTED[id]) {
    port = 'Unsupported';
    note = UNSUPPORTED[id];
  } else {
    port = 'Planned';
    note = PLANNED_NOTE[id] || p.description;
  }
  rows.push({ id, name: p.vencordName, desc: p.description, port, note, setting });
}

function lit(s) {
  if (s === '') return '""';
  return '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';
}

const lines = [];
lines.push('//! Generated from Vencord\'s `src/plugins`; see the module docs for how to read it.');
lines.push('//!');
lines.push('//! Regenerate with `gen-catalog.js`; do not hand-edit.');
lines.push('');
lines.push('use super::{Plugin, Port, Setting};');
lines.push('');
lines.push('/// Every Vencord plugin, with what became of it here.');
lines.push('///');
lines.push('/// Ids, names and descriptions come from Vencord\'s own source, so a familiar name maps to a');
lines.push('/// familiar plugin and one that does not is never quietly dropped.');
lines.push('pub const ALL: &[Plugin] = &[');
for (const r of rows) {
  lines.push('\tPlugin {');
  lines.push(`\t\tid: ${lit(r.id)},`);
  lines.push(`\t\tname: ${lit(r.name)},`);
  lines.push(`\t\tdescription: ${lit(r.desc)},`);
  lines.push(`\t\tport: Port::${r.port},`);
  lines.push(`\t\tnote: ${lit(r.note)},`);
  lines.push(`\t\tsetting: ${r.setting ? 'Some(Setting::' + r.setting + ')' : 'None'},`);
  lines.push('\t},');
}
lines.push('];');

const output = process.env.CATALOG_OUT ?? 'crates/extensions/src/builtin_plugins/catalog.rs';
writeFileSync(output, lines.join('\n') + '\n');

const byPort = {};
for (const r of rows) byPort[r.port] = (byPort[r.port] || 0) + 1;
console.log('wrote catalog.rs:', rows.length, 'entries');
console.log(byPort);
console.log('toggleable:', rows.filter(r => r.setting).map(r => `${r.id} -> ${r.setting}`));
