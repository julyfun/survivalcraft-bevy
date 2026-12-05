# Stable presentation keys. IDs are not English phrases; variables are part of the API.
ui-inventory-title = Inventory
ui-crafting-hand = Handcrafting
ui-crafting-table = Crafting
ui-furnace-title = Furnace
ui-furnace-batch = Batch
ui-furnace-fuel = Fuel
ui-inventory-split = Split
ui-menu-play = Play
ui-menu-content = Content
ui-menu-settings = Settings
ui-menu-help = Help
ui-language-name = English (US)
ui-sound-on = on
ui-sound-off = off
ui-empty-hand = Empty hand
ui-health-food-held = Health { $health }%   Food { $food }%   |   { $held }
ui-held-count = { $item } x{ $count }
ui-settings =
    Mouse sensitivity { $sensitivity }   [ - / = ]
    Sound { $sound }   [ M ]
    Language: { $language }   [ L ]
ui-setting-performance = Performance overlay: { $state }   [ P ]
ui-settings-back = Back   [ Esc ]
ui-setting-starter-chests = Debug mode (next world entry): { $state }   [ B ]
ui-debug-title = Debug mode
ui-debug-level = Level: { $level }
ui-debug-supplies = Spawn supply chests nearby
ui-debug-level-up = + Increase level
ui-debug-level-down = − Decrease level
ui-debug-close = Return to game (F3 / Esc)
ui-content-count = { $blocks } block definitions  /  { $recipes } packaged recipes
ui-controls-help =
    WASD move   /   Mouse look   /   Space jump or swim   /   Shift toggle crouch
    Left click dig   /   Right click build   /   1-9 / 0 select   /   E inventory / craft   /   C body / clothing   /   F creative flight   /   Esc pause
    G edit item/block   /   Drag the crossbow string to cock
ui-item-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
    }
ui-chest-title = Chest
ui-body-food-title = Body/Food
ui-food-too-sick = You feel too sick to eat this
ui-food-full = You are full, no more food!
ui-food-very-risky = It tastes horrible, no more!
ui-food-risky = It tastes odd, no more
ui-food-over-satiated = Eat something else, you will get sick!
ui-food-repeated = You eat this too often
ui-food-well-fed = You have eaten well
ui-food-good = Good, but you want more
ui-food-nausea = You feel nauseous
ui-death-respawn = Tap to respawn
ui-death-restart = Tap to restart adventure
ui-death-cruel = Cannot respawn in "Cruel" game mode
ui-death-message =
    YOU HAVE DIED

    Cause of death: { $cause }

    { $action }

# World browser / lifecycle. Seeds and names remain untranslated save data.
ui-world-leave = Quit
ui-world-back = <
ui-world-title = Existing Worlds
ui-world-new-title = Start A New World
ui-world-loading = Loading / Saving World...
ui-world-empty = No worlds yet. Create a new world to begin.
ui-world-damaged = Unable to read this save
ui-world-details =
    { $size } · { $saved } · { $players ->
        [one] { $players } player
       *[other] { $players } players
    } · { $mode }
ui-world-play = Play!
ui-world-new = New World
ui-server-join = Join Server
ui-server-description = Connect directly to the world running on the server.
ui-server-address = Server IP:port:
ui-server-player = Player Name:
ui-server-connect = Connect
ui-server-cancel = Cancel
ui-server-connecting = Connecting...
ui-server-invalid-address = Enter an IP address and port, e.g. 127.0.0.1:40100.
ui-server-invalid-player = Enter a player name of 1–32 characters.
ui-server-failed = Connection failed
ui-server-incompatible = Client and server versions differ. Update both.
ui-server-credential-error = This server no longer recognizes this character's credential.
ui-server-already-connected = This character is already connected. Use another player name.
ui-server-full = The server is full.
ui-server-timeout = The server did not complete the connection. Try again.
ui-server-reconnecting = Connection interrupted. Reconnecting…
ui-world-create = Create World
ui-world-name = Enter World Name:
ui-world-seed = Enter Seed:
ui-world-seed-hint = Leave blank for a random seed
ui-world-mode = Game Mode:
ui-world-invalid-name = Error: invalid world name!
ui-mode-creative = Creative
ui-mode-creative-description = In Creative mode you have an infinite supply of all items and all blocks can be mined infinitely fast. You are also immortal and can fly. This mode is ideal for pure building.
ui-mode-harmless = Harmless
ui-mode-harmless-description = Harmless is the easy survival mode. Animals will not attack unprovoked. Falls are less deadly. Health regeneration is very quick. Digging is 25% faster.
ui-mode-survival = Survival
ui-mode-survival-description = Survival is the default mode. There is danger, but you will be able to respawn at your last sleep position when you die. If you feel it's too easy, try Challenging mode.
ui-mode-challenging = Challenging
ui-mode-challenging-description = Challenging is the advanced survival mode. Dangerous animals will spawn more frequently. Temperature, hunger and health simulation is tougher. You cannot place blocks while in the air.
ui-mode-cruel = Cruel
ui-mode-cruel-description = Cruel mode is the same as Challenging, but you will not be able to respawn. Play wisely, because if you die, your world is lost! Once the mode is set to cruel, it cannot be changed back.
ui-mode-adventure = Adventure
ui-mode-adventure-description = Adventure mode is for players who want to create quest maps and share them with others. In this mode you cannot dig without tools and health does not regenerate. Create your quest map in Creative mode and change it to Adventure before uploading.

# Offline world properties.
ui-world-properties = ...
ui-world-properties-title = World Properties
ui-world-apply = Apply Changes
ui-world-discard-title = Abandon changes?
ui-world-discard-message = You changed some world properties, but they have not been applied yet.
ui-world-discard = Yes
ui-world-keep = No

ui-sleep-dry-land = You must be on dry land
ui-sleep-uncomfortable = Too uncomfortable to sleep
ui-sleep-not-tired = You are not tired enough
ui-sleep-too-wet = You are too wet
ui-sleep-shelter = You need a better shelter
ui-sleep-faint = You will faint, go to sleep!
ui-sleep-falling = You are falling over, sleep
ui-sleep-very-tired = You are very tired, sleep
ui-sleep-tired = You are tired, take a nap
ui-sleep-exhausted = Can't go no more
ui-sleep-wet-wake = Brrr, wet!
ui-sleep-early-wake = Ehh... what time is it?
ui-sleep-zzz = Zzz...
ui-sleep-aaa = Aaa...
ui-sleep-wake-prompt = Tap to wake up early
ui-sleep-unconscious = You fell unconscious from lack of sleep
ui-weapon-bow-title = Bow
ui-weapon-crossbow-title = Crossbow
ui-weapon-musket-title = Musket
ui-weapon-load-arrow = Load arrow
ui-weapon-pull = Pull
ui-weapon-load-bolt = Load bolt
ui-weapon-load-powder = Load gunpowder
ui-weapon-load-wad = Load cotton wad
ui-weapon-load-bullet = Load bullet
ui-weapon-ready = Ready to fire
ui-shot-load-arrow = Load an arrow first
ui-shot-draw-crossbow = Draw the crossbow first
ui-shot-load-bolt = Load a bolt first
ui-shot-load-powder = Load gunpowder first
ui-shot-blind = No bullet, blind shot fired
ui-shot-pvp-disabled = Player-on-player attacks are disabled
ui-shot-requires-level = Must be level { $level } to use { $item }

ui-voltage-title = Adjust Voltage
ui-voltage-value = { $volts }V ({ $state })
ui-voltage-low = Low
ui-voltage-high = High
ui-voltage-ok = OK
ui-voltage-cancel = Cancel
ui-voltage-changed = The item or block changed. Open the editor again.
ui-voltage-reach = Move closer and look directly at the block.
ui-voltage-invalid = This voltage or item cannot be edited.

ui-delay-title = Adjust Delay
ui-delay-value = { $seconds } seconds
ui-delay-invalid = This delay or item cannot be edited.

ui-too-many-creatures = Too many creatures

ui-time-button = Time [T]
ui-time-pointer-hint = Hold Alt to click
ui-time-dawn = Dawn
ui-time-noon = Noon
ui-time-dusk = Dusk
ui-time-midnight = Midnight

ui-menu-paused = Paused
ui-pause-days = World days survived: { $days }
ui-menu-resume = Resume
ui-home-credit = Original game: Candy Rufus Games
ui-world-scanning = Scanning worlds...

ui-world-summary =
    { $count ->
        [one] { $count } world
       *[other] { $count } worlds
    } · { $size }

ui-world-none = No worlds
ui-world-delete = Delete
ui-world-delete-title = Delete World
ui-world-delete-message = Delete "{ $name }"? This world will be irrecoverably deleted.
ui-world-delete-yes = Yes
ui-world-delete-no = No
ui-world-options = Change World Options:
ui-world-options-open = Options...
ui-world-options-title = Change World Options
ui-option-respawn = Adventure Respawn:
ui-option-mechanics = Adventure Survival Mechanics:
ui-option-friendly-fire = Player-on-Player Attacks:
ui-option-allowed = Allowed
ui-option-not-allowed = Not Allowed
ui-option-disallowed = Disallowed
ui-option-enabled = Enabled
ui-option-disabled = Disabled
ui-option-respawn-description = Allow respawning after death in Adventure mode. Otherwise, death restarts the adventure world.
ui-option-mechanics-description = Enable survival mechanics such as hunger, fatigue and body temperature in Adventure mode.
ui-option-friendly-fire-description = Choose whether players can attack and hurt other players.
ui-inventory-entry = Craft (E)
    Hold Alt to click
ui-self-view-entry = Equipment (C)
ui-action-entry = Action
ui-action-load = Load (G)
ui-action-sneak = Sneak (Shift)
ui-hud-level = Level { $level }

ui-server-setup-title = Create Server World
ui-server-setup-waiting = Waiting for World Creation
ui-server-setup-creating = Creating Server World...
ui-server-setup-hint = You will join automatically when ready. Go back to disconnect.
ui-server-setup-not-owner = Another player is configuring the world. Please wait.
ui-server-setup-disconnected = Server connection lost. Please reconnect.
ui-server-setup-failed = World creation failed. Check the settings or server log and try again.
