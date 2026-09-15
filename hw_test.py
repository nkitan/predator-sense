#!/usr/bin/env python3
"""
Interactive Hardware Component Test
====================================
Tests each lighting component individually, waiting for user confirmation.
Results are logged to hw_test_results.txt for debugging.
"""
import sys
import time
from predator_ctl import PredatorLighting, make_9byte_report, KEYBOARD_VID, KEYBOARD_PID, KEYBOARD_INTERFACE, KEYBOARD_USAGE_PAGE

pl = PredatorLighting()
results = []

# ── Helpers ──────────────────────────────────────────────────────────────────

def log(msg):
    print(msg)
    results.append(msg)

def ask(question) -> str:
    """Prompt user and return their answer (y/n/s for skip)."""
    while True:
        ans = input(f"  >> {question} [y=yes/n=no/s=skip]: ").strip().lower()
        if ans in ('y', 'n', 's'):
            return ans
        print("     Please enter y, n, or s.")

def confirm(description) -> bool:
    ans = ask(f"Did {description}?")
    if ans == 'y':
        log(f"  [PASS] {description}")
        return True
    elif ans == 'n':
        log(f"  [FAIL] {description}")
        return False
    else:
        log(f"  [SKIP] {description}")
        return None

def separator(title):
    print()
    print("=" * 60)
    print(f"  {title}")
    print("=" * 60)

def pause(msg="Press Enter to continue..."):
    input(f"\n  {msg}")

# ── Component Tests ───────────────────────────────────────────────────────────

def test_keyboard_static():
    separator("1. KEYBOARD — Static Color (set_keyboard_static)")

    colors = [
        ("RED",   (255, 0, 0)),
        ("GREEN", (0, 255, 0)),
        ("BLUE",  (0, 0, 255)),
        ("WHITE", (255, 255, 255)),
        ("OFF",   (0, 0, 0)),
    ]
    for name, (r, g, b) in colors:
        log(f"\n  Setting keyboard to {name} ({r},{g},{b})...")
        pl.set_keyboard_static(r, g, b)
        time.sleep(0.3)
        confirm(f"entire keyboard turned {name}")

def test_keyboard_brightness():
    separator("2. KEYBOARD — Brightness Levels")
    log("  Setting keyboard to WHITE first...")
    pl.set_keyboard_static(255, 255, 255)
    time.sleep(0.3)

    # Test UI levels 10, 8, 6, 4, 2, 0 (maps to hw b_inv 0,1,2,3,4 approx)
    for ui_level in [10, 8, 6, 4, 2, 0]:
        hw_binv = round((10 - ui_level) * 4 / 10)
        log(f"\n  Setting brightness UI={ui_level}/10  (hw b_inv={hw_binv})...")
        pl.set_keyboard_static(255, 255, 255, brightness=ui_level)
        time.sleep(0.3)
        confirm(f"keyboard brightness changed noticeably (UI {ui_level}/10)")

def test_keyboard_zones():
    separator("3. KEYBOARD — Zone Colors (matrix streaming via set_keyboard_zones)")
    log("  Setting 4 zones: Z1=RED, Z2=GREEN, Z3=BLUE, Z4=YELLOW...")
    pl.set_keyboard_zones([(255,0,0),(0,255,0),(0,0,255),(255,255,0)])
    time.sleep(0.3)
    confirm("keyboard shows 4 different color zones (red left → yellow numpad)")
    log("\n  Checking which keys are unlit — observe carefully.")
    pause("Look at the keyboard. Note any dark/unlit keys, then press Enter.")
    unlit = input("  Enter unlit key names (comma-separated, or 'none'): ").strip()
    log(f"  [INFO] Unlit keys reported: {unlit}")

def test_magkey():
    separator("4. MAGKEY 3.0 (WASD) — set_magkey_cluster")
    log("  Setting keyboard to BLUE first so WASD contrast is visible...")
    pl.set_keyboard_static(0, 0, 255)
    time.sleep(0.5)

    log("\n  Setting WASD to ORANGE (255,100,0)...")
    pl.set_magkey_cluster(255, 100, 0)
    time.sleep(0.3)
    confirm("W A S D keys turned orange while rest of keyboard is blue")

    log("\n  Setting WASD to OFF (0,0,0)...")
    pl.set_magkey_cluster(0, 0, 0)
    time.sleep(0.3)
    confirm("W A S D keys turned off")

def test_magkey_individual():
    separator("5. MAGKEY 3.0 — Individual Keys (set_magkey_individual)")
    log("  Setting keyboard to WHITE...")
    pl.set_keyboard_static(255, 255, 255)
    time.sleep(0.5)

    log("\n  W=RED, A=GREEN, S=BLUE, D=YELLOW...")
    pl.set_magkey_individual(
        w=(255, 0, 0),
        a=(0, 255, 0),
        s=(0, 0, 255),
        d=(255, 255, 0),
    )
    time.sleep(0.3)
    confirm("W is red, A is green, S is blue, D is yellow")

def test_lightbar():
    separator("6. REAR LIGHTBAR — Uniform Color (set_lightbar_uniform)")

    colors = [("RED",(255,0,0)), ("CYAN",(0,174,199)), ("OFF",(0,0,0))]
    for name, (r, g, b) in colors:
        log(f"\n  Setting lightbar to {name}...")
        pl.set_lightbar_uniform(r, g, b)
        time.sleep(0.3)
        confirm(f"rear lightbar turned {name}")

def test_lightbar_zones():
    separator("7. REAR LIGHTBAR — 7 Zones")
    log("  Z1=RED, Z2=ORANGE, Z3=YELLOW, Z4=GREEN, Z5=CYAN, Z6=BLUE, Z7=VIOLET...")
    pl.set_lightbar_7zones([
        (255,0,0),(255,80,0),(255,200,0),(0,200,0),(0,174,199),(0,0,255),(150,0,255)
    ])
    time.sleep(0.3)
    confirm("rear lightbar shows 7 distinct colors (rainbow)")

def test_cover_logo():
    separator("8. COVER LOGO — 3 Zones (set_cover_logo_3zones)")
    log("  Z1=RED, Z2=GREEN, Z3=BLUE...")
    pl.set_cover_logo_3zones([(255,0,0),(0,255,0),(0,0,255)])
    time.sleep(0.3)
    confirm("cover (rear Acer Predator) logo shows 3 colors")

def test_base_logo():
    separator("9. BASE LOGO (set_base_logo)")
    log("  Setting base logo to RED...")
    pl.set_base_logo(255, 0, 0)
    time.sleep(0.3)
    confirm("base logo turned red")
    log("\n  Setting base logo to OFF...")
    pl.set_base_logo(0, 0, 0)
    time.sleep(0.3)
    confirm("base logo turned off")

def test_set_all():
    separator("10. SET ALL — Uniform (set_all)")
    log("  Setting EVERYTHING to TEAL (0,174,199)...")
    pl.set_all(0, 174, 199)
    time.sleep(0.5)
    confirm("ALL components (keyboard, WASD, lightbar, logos) turned teal simultaneously")
    log("\n  Setting EVERYTHING OFF...")
    pl.set_all(0, 0, 0)
    time.sleep(0.3)
    confirm("ALL components turned off")

def test_brightness_apply():
    separator("11. BRIGHTNESS — apply_brightness()")
    log("  Setting keyboard+WASD to WHITE first...")
    pl.set_keyboard_static(255, 255, 255)
    pl.set_magkey_cluster(255, 255, 255)
    pl.set_lightbar_uniform(255, 255, 255)
    time.sleep(0.5)

    for ui_level in [10, 5, 0]:
        hw_binv = round((10 - ui_level) * 4 / 10)
        log(f"\n  apply_brightness({ui_level}) → hw b_inv={hw_binv}...")
        pl.apply_brightness(ui_level)
        time.sleep(0.3)
        confirm(f"all lights changed brightness to UI={ui_level}/10 level")

# ── Main ──────────────────────────────────────────────────────────────────────

def main():
    print()
    print("╔══════════════════════════════════════════════════════════╗")
    print("║     Predator Hardware Component Interactive Test         ║")
    print("║  Answer y/n for each test. Results saved to log file.   ║")
    print("╚══════════════════════════════════════════════════════════╝")
    print()
    print("  We will test each component one at a time.")
    print("  Type 's' to skip any test.")
    pause("Press Enter to begin...")

    tests = [
        ("Keyboard Static",       test_keyboard_static),
        ("Keyboard Brightness",   test_keyboard_brightness),
        ("Keyboard Zones",        test_keyboard_zones),
        ("MagKey Cluster",        test_magkey),
        ("MagKey Individual",     test_magkey_individual),
        ("Lightbar Uniform",      test_lightbar),
        ("Lightbar 7 Zones",      test_lightbar_zones),
        ("Cover Logo",            test_cover_logo),
        ("Base Logo",             test_base_logo),
        ("Set All",               test_set_all),
        ("Apply Brightness",      test_brightness_apply),
    ]

    for name, fn in tests:
        print(f"\n  Next test: [{name}]")
        ans = input("  Run this test? [y/s]: ").strip().lower()
        if ans == 's':
            log(f"\n[SKIPPED] {name}")
            continue
        fn()

    # Save results
    out = "\n".join(results)
    with open("hw_test_results.txt", "w") as f:
        f.write(out)
    print()
    print("=" * 60)
    print("  Testing complete. Results saved to hw_test_results.txt")
    print("=" * 60)

if __name__ == "__main__":
    main()
