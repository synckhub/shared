automatic = Automatic
light = Light
dark = Dark
large = Large
compact = Compact
standard = Standard
font-inter = Inter
font-system = System
text-strongest = Black
text-strong = Near black (Word)
text-soft = Dark grey
text-softer = Grey
comment-unknown-author = Unknown author
print-native-error = The printing system could not complete the job.
print-window-unavailable = The document window is unavailable.
close-tab = Close Tab
open-tabs = Open Tabs
tab-contents = Everything in This File
restore = Restore Window
maximize = Maximize Window
minimize = Minimize Window
close-window = Close Window
settings-load-error = Settings file has an error: { $error }
settings-save-error = Settings file could not be saved cleanly: { $error }
settings-save-conflict = An external edit was kept in { $path }.
ribbon-more = More Ribbon Commands

accept-all-changes = Accept All
reject-all-changes = Reject All
review-truncated = { $excerpt }…
review-whitespace = Whitespace
review-accept = Accept
review-reject = Reject
agent = Agent
agent-disconnected = Open a document first.
agent-claude = Claude
agent-chatgpt = ChatGPT
agent-connecting = Connecting…
agent-none = Connect Claude or ChatGPT
agent-set-up = Set Up
agent-settings = Assistant settings
agent-not-installed = Not installed
agent-signed-out = Not signed in. In Terminal, run “{ $command }”.
agent-connect-failed = Could not connect: { $detail }
agent-install = How to Install
agent-copy-command = Copy Command
agent-api-key = API key
agent-new = New conversation
agent-list = All conversations
agent-past = Conversations
agent-at-work = Working…
agent-include = Let the assistant use another open file
agent-include-name = Let the assistant use “{ $name }” too
agent-leave-out = Leave out of this conversation
agent-forget = Delete this conversation
agent-copy = Copy
agent-model = Model
agent-search-models = Search models
agent-models-more = Show More
agent-effort = Reasoning
agent-speed = Speed
agent-level-standard = Standard
agent-level-low = Low
agent-level-medium = Medium
agent-level-high = High
agent-level-xhigh = Extra high
agent-level-max = Maximum
agent-level-fast = Fast
agent-claude-fast = Up to 2.5× faster. Paid from usage credits, not your plan.
agent-waiting = Waiting
agent-stop = Stop
agent-stopped = Stopped
agent-placeholder = Ask, or say what to change
agent-send = Send
dictation-start = Dictate
dictation-stop = Stop dictating
dictation-delete-about = Delete what was dictated
dictation-close = Close
dictation-move = Move
dictation-hide = Hide Dictation Bar
dictation-language = Dictating in { $language }
dictation-add-language = Add a language
dictation-denied = Allow the microphone and speech recognition in this computer’s privacy settings.
dictation-no-microphone = No microphone was found.
dictation-unavailable = This computer cannot take dictation in this language yet. Add it under Dictation in its keyboard settings.
dictation-downloading = This computer is downloading the language. Try again in a moment.
dictation-no-download = The language could not be downloaded. Check the internet connection.
dictation-damaged = The language did not arrive whole.
dictation-no-language = TinyASR does not know this language. Choose another one under Agent in Settings.
dictation-off = Dictation is turned off on this computer. Turn it on in its keyboard settings and try again.
dictation-settings = Open Settings
dictation-failed = Dictation stopped: { $detail }
agent-ready = Ready
agent-working = Working… { $time }
agent-thinking = Thinking…
agent-thought = Thoughts
agent-step-read = { $state ->
    [running] Reading the document…
    [failed] Could not read the document
   *[done] Read the document
}
agent-step-find = { $state ->
    [running] Looking for “{ $text }”…
    [failed] Could not look for “{ $text }”
   *[done] Looked for “{ $text }”
}
agent-step-replace = { $state ->
    [running] Changing “{ $old }”…
    [failed] Could not change “{ $old }”
   *[done] Changed “{ $old }” to “{ $new }”
}
agent-step-remove = { $state ->
    [running] Removing “{ $old }”…
    [failed] Could not remove “{ $old }”
   *[done] Removed “{ $old }”
}
agent-step-write = { $state ->
    [running] Writing… { $words ->
        [one] 1 word
       *[other] { $words } words
    }
    [failed] Could not write in the document
   *[done] Wrote { $words ->
        [one] 1 word
       *[other] { $words } words
    }
}
agent-step-set = { $state ->
    [running] Filling in values and settings…
    [failed] Could not fill in a value
   *[done] Filled in values and settings
}
agent-step-show = { $state ->
    [running] Looking at { $place }…
    [failed] Could not look at { $place }
   *[done] Looked at { $place }
}
agent-step-change = { $state ->
    [running] Making { $count ->
        [one] a change
       *[other] { $count } changes
    }…
    [failed] Could not make { $count ->
        [one] a change
       *[other] { $count } changes
    }
   *[done] Made { $count ->
        [one] a change
       *[other] { $count } changes
    }
}
agent-step-comment = { $state ->
    [running] Writing a comment…
    [failed] Could not write a comment
   *[done] Wrote a comment
}
agent-step-pages = { $state ->
    [running] Arranging the pages…
    [failed] Could not arrange the pages
   *[done] Arranged the pages
}
agent-step-add-part = { $state ->
    [running] Adding “{ $name }”…
    [failed] Could not add “{ $name }”
   *[done] Added “{ $name }”
}
agent-step-rename-part = { $state ->
    [running] Renaming “{ $name }”…
    [failed] Could not rename “{ $name }”
   *[done] Renamed “{ $name }”
}
agent-step-move-part = { $state ->
    [running] Moving “{ $name }”…
    [failed] Could not move “{ $name }”
   *[done] Moved “{ $name }”
}
agent-step-delete-part = { $state ->
    [running] Asking to remove “{ $name }”…
    [failed] Could not ask to remove “{ $name }”
   *[done] Asked to remove “{ $name }”
}
agent-step-ask = { $state ->
    [running] Reading the questions…
    [failed] Could not read the questions
   *[done] Read the questions
}
agent-step-check = { $state ->
    [running] Checking for mistakes…
    [failed] Could not check for mistakes
   *[done] Checked for mistakes
}
agent-step-query = { $state ->
    [running] Looking through the tables…
    [failed] Could not look through the tables
   *[done] Looked through the tables
}
agent-step-look = { $state ->
    [running] Looking at the screen…
    [failed] Could not look at the screen
   *[done] Looked at the screen
}
agent-step-open = { $state ->
    [running] Showing it on the screen…
    [failed] Could not show it on the screen
   *[done] Showed it on the screen
}
agent-step-adjust = { $state ->
    [running] Changing the view…
    [failed] Could not change the view
   *[done] Changed the view
}
agent-step-web = { $state ->
    [running] Searching the web…
    [failed] Could not search the web
   *[done] Searched the web
}
agent-step-search = { $state ->
    [running] Searching the web for “{ $query }”…
    [failed] Could not search the web for “{ $query }”
   *[done] Searched the web for “{ $query }”
}
agent-step-page = { $state ->
    [running] Reading { $page }…
    [failed] Could not read { $page }
   *[done] Read { $page }
}
agent-add-context = Attach context
agent-remove-context = Remove context
agent-proposals = Proposed edits
agent-stale-edit = This part has changed.

cancel = Cancel
comment-resolve = Resolve
delete-comment = Delete Comment
comment-reopen = Reopen
comment-write = Write a comment…
comment-reply = Write a reply…
comment-post = Post
comment-reply-button = Reply
comment-shared = Shared
comment-internal = Internal
comment-resolved = Resolved
comment-detached = Detached
comments-empty = No comments yet.
comment-unknown-time = Unknown time
comment-just-now = Just now
comment-minutes-ago = { $count ->
    [one] 1 minute ago
   *[other] { $count } minutes ago
    }
comment-hours-ago = { $count ->
    [one] 1 hour ago
   *[other] { $count } hours ago
    }
comment-days-ago = { $count ->
    [one] 1 day ago
   *[other] { $count } days ago
    }
copy-path = Copy Path
reveal-finder = Show in Finder
reveal-explorer = Show in File Explorer
home-recent = Recent
no-recent = Nothing yet
home-open = Open
# When a recent document was last changed.
today-at = Today, { $time }
yesterday-at = Yesterday, { $time }
short-date = { $day } { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
    } { $year }
settings = Settings
settings-choice = { $setting } · { $value }
appearance = Appearance
theme = Theme
theme-about = Automatic follows your computer.
accent-color = Color
accent-color-about = Of the top of the window, the main buttons and what is selected. Your documents keep their own.
accent-green = Green
accent-blue = Blue
accent-orange = Orange
accent-red = Red
interface-font = Font
interface-font-about = For menus, buttons and panels. Your documents keep their own.
interface-text = Text darkness
interface-size = Size
settings-search = Search settings
settings-pages = Settings pages
settings-results = Search results
settings-no-match = No setting matches your search.
settings-found-in = { $page } › { $group }
settings-ribbon = Show the ribbon's buttons
settings-ribbon-about = Turn it off to keep only the ribbon's tabs, which open when you click them.
settings-updates = Updates
settings-updates-automatic = Automatic updates
settings-updates-none = This copy of { $app } does not update itself.
settings-statistics = Statistics
settings-statistics-share = Share anonymous statistics
settings-statistics-about = Once a day, { $app } sends how often each thing is used and what fails, so that we know what to improve. Never your documents, their names or who you are.
settings-statistics-reports = What is sent
settings-statistics-reports-about = The last report and the next one, word for word. We add only the day and the country.
settings-statistics-show = See What Is Sent
settings-statistics-hide = Hide
settings-statistics-last = Last report
settings-statistics-next = Next report, until now
settings-statistics-none = Nothing has been sent yet.
settings-shortcuts = Keyboard shortcuts
settings-own = Your own
settings-own-shortcuts = Change a shortcut
settings-own-shortcuts-about = Write it in your shortcuts file, for example "cmd-j": "{ $example }". { $app } uses it as soon as you save.
settings-open-keymap = Open Shortcuts File
settings-version = Version { $version }
settings-restore = Restore Defaults
settings-reset = Restore Default
settings-reset-named = Restore the default of { $setting }
settings-close = Close Settings
settings-general = General
settings-you = You
settings-name = Your name
settings-assistants = Assistants
settings-dictation = Dictation
settings-dictation-engine = Listens with
settings-dictation-engine-about = Apple makes fewer mistakes, and TinyASR shows your words sooner.
dictation-apple = Apple
dictation-tiny-asr = TinyASR
settings-dictation-languages = Languages
settings-dictation-about = What you speak to the assistant. While you dictate, click the language to change it or add another.
settings-dictation-system = This computer’s language
settings-dictation-add = Add a Language…
settings-name-about = Signs your comments and tracked changes. Leave it empty to use the name of your account on this computer.
settings-file-group = Settings file
settings-file = All your settings in one file
settings-file-about = Copy it to another computer to have the same settings there.
settings-colours = Colors
settings-interface = Menus, buttons and panels
open-settings-file = Open Settings File
comments = Comments
recovery-title = Recover unsaved documents
recovery-description = These documents have changes that were never saved.
restore-draft = Restore
discard-draft = Discard
restore-all-drafts = Restore All
discard-all-drafts = Discard All
discard-all-title = Discard { $count } unsaved documents?
discard-all-detail = Their changes cannot be brought back.
command-palette = Command Palette
quick-open = Quick Open
no-matches = No matches
searching = Searching…
update-ready = Update
check-for-updates = Check for Updates
update-checking = Checking for updates…
update-current = You have the newest version.
update-failed = Could not check for updates. Try again later.
update-downloading = Downloading an update…
update-required = Update required
update-required-about = Version { $version } or newer is needed.
update-download = Download
update-important = Update ready
update-important-about = Restart to finish updating.
update-restart = Restart to Update
update-later = Remind me in 1 hour
update-not-released = This build does not update itself.

actual-size = Actual Size
back = Back
edit-menu = Edit
explorer = Explorer
file-menu = File
forward = Forward
home = Home
next-tab = Next Tab
open-folder = Open Folder…
previous-tab = Previous Tab
print = Print…
print-job-error = Could not print: { $error }
toggle-sidebar = Toggle Right Sidebar
toggle-left-sidebar = Toggle Left Sidebar
zoom-in = Zoom In
zoom-out = Zoom Out

comment-kind-note = Note
comment-kind-highlight = Highlight
comment-kind-underline = Underline
comment-kind-strike = Strikethrough
comment-kind-text-box = Text box
comment-kind-ink = Ink
comment-kind-stamp = Stamp
comment-kind-shape = Shape
comment-kind-other = Annotation
comment-metadata = { $kind } · { $date }
comment-metadata-status = · { $status }
comment-count = { $count }
comment-filter = Filter comments
comment-filter-all = All
comment-filter-open = Open
comment-filter-mine = Mine
comment-actions = Comment actions
comment-edit = Edit comment
comment-save = Save
comment-make-internal = Make Internal
comment-make-shared = Make Shared
comments-no-matches = No comments match this filter.

tool-increase = Increase
tool-decrease = Decrease
picture = Picture
crop-picture = Crop
reset-picture-size = Reset Size
edit-picture-alt = Alt Text…
picture-alt-label = Alt Text
picture-none = Click a picture to format it.

# On-device selection actions
local-ai-summarise = Summarise
local-ai-rewrite = Rewrite
local-ai-instruction = How should this read?
local-ai-instruction-example = For example, use plainer language
local-ai-before = Before
local-ai-after = After
local-ai-reading = Reading selection…
local-ai-generating = Working…
local-ai-cancel = Cancel
local-ai-close = Close
local-ai-copy = Copy
local-ai-accept = Accept
local-ai-needs-download = The system is still preparing its on-device model.
local-ai-old-mac = Requires macOS 26 or later.
local-ai-ineligible-mac = Apple Intelligence is unavailable on this Mac.
local-ai-enable-apple = Turn on Apple Intelligence in System Settings to use this action.
local-ai-windows-runtime = Requires a supported Windows AI device and the Windows App Runtime.
local-ai-windows-disabled = Turn on the local model in Windows Settings to use this action.
local-ai-windows-capability = This app installation lacks permission to use Windows system models.
local-ai-windows-update = Update Windows to use the on-device model.
local-ai-unsupported = This device has no available on-device language model.
local-ai-too-long = The selection is too long for the on-device model. Select a shorter passage.
local-ai-instruction-too-long = Use a shorter rewrite instruction.
local-ai-read-selection = The selected text could not be read.
local-ai-refused = The on-device model declined this request.
local-ai-failed = The on-device model could not finish this request.
local-ai-cancelled = Generation was cancelled.

tool-locked = Locked

window-title-bar = Title bar
document-tabs = Open documents
close-document-tab = Close { $title }
unsaved-tab = Unsaved changes
left-sidebar-controls = Left panels
right-sidebar-controls = Right panels
panel-move-up = Move Up
panel-move-down = Move Down
panel-move-left = Move to Left Side
panel-move-right = Move to Right Side
panel-reset-places = Reset All Panel Positions
panels = Panels
panels-places = Positions
panels-drag = Drag a panel's icon to move it
panels-drag-about = Up, down, or to the other side of the window. You can also move panels here.
panels-left = Left side
panels-right = Right side
panels-none = No panels here
panels-none-about = Drag an icon to this edge of the window to bring this side back.
panel-move-up-named = Move { $panel } up
panel-move-down-named = Move { $panel } down
ribbon-controls = Ribbon
ribbon-letters = Show the Letters of the Ribbon
key-alt = Alt
key-option = ⌥ Option
ribbon-tab-list = Ribbon tabs
picker-results = Results
picker-active-result = { $label }, { $position } of { $count }
selection-actions = Selection actions

ax-fixture-title = Accessibility fixture
ax-fixture-press = Run fixture action
ax-fixture-disabled = Unavailable fixture action
ax-fixture-tab = Fixture tab
ax-fixture-input = Fixture text
ax-fixture-table = Fixture table
ax-fixture-pressed = Fixture action received

comment-accessibility-description = By { $author } · { $metadata }
comment-accessibility-reply = Reply by { $author }
explorer-empty = Nothing here yet
explorer-new = New
explorer-open = Open
explorer-close-folder = Close Folder
explorer-close-file = Close File
explorer-loading = Loading…
explorer-name = Name
view-menu = View
window-menu = Window
undo-step = Undo { $step }
redo-step = Redo { $step }
zoom-percent = { $percent }%
expand-ribbon = Expand Ribbon
collapse-ribbon = Collapse Ribbon
agent-selection = Selection
agent-copy-failed = The assistant’s copy could not be used: { $detail }
search = Search
search-in-files = All files
search-names = Names only
search-nowhere = Open a folder or a file to search.
search-running = Searching…
search-more = More results. Showing the first 1,000 matches.
search-none = No matches.
search-count = { $count ->
    [one] { $count } match
   *[other] { $count } matches
}
explorer-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
}
find-match-case = Match case
find-whole-word = Whole words
find-previous = Previous match
find-next = Next match
find-count = { $current } of { $total }
replace-with = Replace with
replace = Replace
replace-all = Replace all
color-from-screen = Color from the Screen…
