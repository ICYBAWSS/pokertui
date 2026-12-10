# pokertui

I just thought this would be a cool and easy way for me and my friends to play poker.

So I made this poker game that runs right in your terminal. One person hosts, everyone else joins using a 5-digit room code. That's pretty much it.

There's no setup, no websites, no server to manage u just open up your terminal and play.

## Screenshots

<p align="center">
  <img src="assets/screens/menu.png" alt="Main menu" width="720">
</p>

<p align="center">
  <img src="assets/screens/lobby.png" alt="Table lobby with a room code and bots" width="720">
</p>

<p align="center">
  <img src="assets/screens/your-turn.png" alt="At the table, your turn to act" width="720">
</p>

<p align="center">
  <img src="assets/screens/showdown.png" alt="Showdown with winning hand and chip payout" width="720">
</p>

## Getting started

**macOS / Linux**

```bash
curl -fsSL https://raw.githubusercontent.com/ICYBAWSS/pokertui/main/install.sh | sh
```

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/ICYBAWSS/pokertui/main/install.ps1 | iex
```
- **for temp install (deletes itself after u quit)**
    - use flag ```-s -- --temp ``` on macOS/Linux
    - or ```-Temp``` on Windows



**Or install directly with Rust:**

```bash
cargo install --git https://github.com/ICYBAWSS/pokertui --locked
```

Once installed, just run:

```bash
poker
```

You'll get a menu where you can host a game or join one using a code your friend gives you.

You can also use commands to jump in faster like:
```bash
poker join [code]
```

## Updating
Run `poker update`. It fetches the newest release and replaces your copy. Running the install command above again does the same thing, so it always leaves you on the latest version. (If you installed with Cargo, re-run `cargo install --git https://github.com/ICYBAWSS/pokertui --locked --force`.)

## Uninstalling

Remove the program first, then (optionally) your saved data.

**macOS / Linux (installed with the script)**

```bash
rm ~/.local/bin/poker
```

If you set `POKER_INSTALL_DIR`, delete `poker` from that folder instead.

**Windows (PowerShell)**

```powershell
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Programs\poker"
```

The installer also added that folder to your user PATH. To remove it, open *Edit environment variables for your account* and delete the `...\Programs\poker` entry from `Path`.

**Installed with Rust**

```bash
cargo uninstall pokertui
```

**Saved data (optional)**

Your name, settings, stats and hand histories live outside the program, so they stay behind unless you delete them:

- macOS: `rm -rf ~/Library/Application\ Support/dev.pokertui.pokertui`
- Linux: `rm -rf ~/.config/pokertui ~/.local/share/pokertui`
- Windows: `Remove-Item -Recurse -Force "$env:APPDATA\pokertui"`

The temporary install (`--temp` / `-Temp`) deletes everything itself when you quit, so there's nothing to uninstall.

## Game modes

There are a few presets, depending on how you want to play.

| Game type | Blinds | Starting stack | Seats | Turn timer |
|---|---|---|---|---|
| Quick Game | 25/50 | 5,000 | 6 | 30s |
| High Roller | 500/1,000 | 100,000 | 6 | 45s |
| Turbo | 50/100 | 3,000 | 6 | 15s |
| Heads-Up | 50/100 | 5,000 | 2 | 30s |
| Custom | Your choice | Your choice | 2–9 | Your choice |

You can press `E` on any preset to change its settings before starting. Custom settings are saved for next time, too.

## Controls

Menus use the arrow keys and Enter, or you can press the number next to an option.

At the table:

| Key | Action |
|---|---|
| `f` | Fold (one key; see *Confirm fold* below) |
| `c` or `x` | Check / Call |
| `r` | Raise (or bet) |
| `a` | All-in (asks you to confirm) |
| `Enter` | Confirms any prompt. Host: deal the next hand now |
| `c` (in the lobby) | Copy the room code |
| `s` / `m` | Show or muck your cards after a hand |
| `i` | Sit back in after sitting out |
| `t` | Chat |
| `?` | Help |
| `Esc` | Leave the table |
| `Ctrl+C` | Quit |

Host only:

| Key | Action |
|---|---|
| `+` | Add a bot (then pick Easy, Medium, Hard or GTO) |
| `k` / `K` | Remove / ban a player (pick them from the numbered list) |
| `Tab` | With `--approve`, pick which waiting player you are answering |
| `Enter` / `y` | Accept the picked player |
| `n` | Decline the picked player (`Y` / `N` accept / decline everyone waiting) |

**Room codes.** A code is 5 random digits, like `48213`. That is easy to read out loud, but it also means someone who tries all 100,000 codes could find a table, so don't treat a table as private. Players on older versions can't join tables made by this version (and the other way round). In the lobby, click `[c] copy code` or press `c` to put the code on your clipboard.

**Confirm fold.** Folding takes one key by default, while all-in always asks first. If you'd rather be asked before folding too, turn on `[6] Confirm fold` in the main menu. It's saved between launches.

**Dealing.** The host presses `Enter` to deal the first hand. After that the next hand deals itself 5 seconds after a hand ends (8 seconds after an all-in), and `Enter` deals it right away. Cards are dealt slowly, and board cards turn one at a time. The winner, chip totals, log line, your hand name and the fireworks all wait until the last card is face up.

The raise menu has a few shortcuts:

- `M` minimum raise
- `H` half pot
- `P` pot
- `A` maximum
- Left / Right arrows to adjust by a big blind
- Or just type an amount (starting with any digit) and hit Enter

A terminal size of at least 80×24 is required. 100×30 or larger looks a lot better.

## How it works

I wanted to avoid making anyone set up their own server just to play a game of poker. I also didn't want to pay for hosting indefinitely, especially for something I was mainly making for me and my friends. So instead, pokertui uses a public MQTT broker to pass messages between players. The host's game acts as the dealer and handles the actual poker logic. Everyone else's game just keeps up with the table.

A few things I had to figure out along the way:

- **Host-authoritative gameplay.** The host shuffles, deals, and validates every action. It sends out signed snapshots of the table, and clients only accept newer versions.
- **Signed messages.** Every packet is signed with Ed25519. The broker can drop or duplicate messages, but it can't just make up new ones or change existing ones.
- **Private hole cards.** Your cards aren't included in the public table state. They're encrypted and sent directly to your player key using X25519 and ChaCha20-Poly1305. Knowing the room code lets you watch the game, but not see everyone's cards.
- **Deck verification.** Before dealing, the host publishes a SHA-256 commitment to the deck. Once the hand is over, it reveals the original deck and nonce so anyone can verify that the deck wasn't changed during the hand.

## Under the hood

Heres basically how the players clients are communicating: 

```text
alice (host)                                  bob (client)
┌───────────────────────────────┐      ┌───────────────────────────────┐
│ ratatui UI                    │      │ ratatui UI                    │
│ game::Table                   │      │ client mirror                 │
│ net::host                     │      │ version checking               │
└───────────────┬───────────────┘      └───────────────┬───────────────┘
                └─────── MQTT over WebSocket ──────────┘
```

Each room gets its own set of MQTT topics:

```text
pokertui/v1/<hex>/events
pokertui/v1/<hex>/snapshot
pokertui/v1/<hex>/secrets/<player-key>
```

The game logic itself is kept separate from the networking and UI. This also made it easier to test things like side pots, odd chips, minimum raises, and heads-up blind order.

There's a 6,250-hand randomized simulation that checks chip conservation after every action, alongside the regular unit tests.

## Public brokers

The game currently supports a few public MQTT brokers:

| Broker | Endpoint |
|---|---|
| EMQX (default) | `wss://broker.emqx.io:8084/mqtt` |
| Mosquitto | `wss://test.mosquitto.org:8081/mqtt` |
| HiveMQ | `wss://broker.hivemq.com:8884/mqtt` |

One thing to keep in mind: none of these use port 443. Some school, hotel, or corporate networks only allow traffic on 443, so the game might not connect on those networks.

You can also provide your own broker using `--broker`.

## Running from source

```bash
git clone https://github.com/ICYBAWSS/pokertui.git
cd pokertui
cargo build --release
./target/release/poker
```

You can also skip the menu and launch a game directly:

```bash
./target/release/poker host --name alice --blinds 25/50 --buyin 5000
./target/release/poker join 48213 --name bob
./target/release/poker spectate 48213
```

Hand histories are saved locally:

- macOS: `~/Library/Application Support/dev.pokertui.pokertui/history`
- Linux: `~/.local/share/pokertui/history`

You can verify or replay a hand using its JSON history file:

```bash
./target/release/poker verify <history-file>
./target/release/poker replay <history-file>
```

## Development

```bash
cargo test
cargo test --test net_live -- --ignored --nocapture
cargo run --example probe
cargo fmt && cargo clippy --all-targets
```

## Stuff I'd like to add eventually 

- [ ] More cheating prevention. The host could stack the deck before committing to it.
- [ ] Host migration / reclaiming seats
- [ ] Reconnecting as the same player
- [ ] Host kick / ban
- [ ] Offline fake-relay integration tests
- [ ] Optional Cloudflare Durable Objects relay
- [ ] Mental poker shuffling
- [ ] Tournaments
- [ ] Delayed spectating
- [ ] Bots with configurable skill
- [ ] Saved rankings of players
