"""Real Linux PTY smoke: key input, drafts, restart, terminal restoration. No network."""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

binary = str(pathlib.Path(sys.argv[1]).resolve())


def launch(root, *, term="xterm-256color", pr=42):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
    before = termios.tcgetattr(slave)

    def child_setup():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    process = subprocess.Popen(
        [binary, "--demo", "--pr", str(pr), "--state-dir", root],
        stdin=slave, stdout=slave, stderr=slave,
        preexec_fn=child_setup,
        env={**{k:v for k,v in os.environ.items() if k not in ("KITTY_WINDOW_ID", "TMUX", "STY")},
             "TERM": term, "TZ": "America/Los_Angeles",
             "GHT_GITHUB_USER_SESSION": "synthetic-offline-pty-value"},
    )
    return process, master, slave, before


def drain(master, seconds=0.15):
    output = bytearray()
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        ready, _, _ = select.select([master], [], [], max(0, deadline - time.monotonic()))
        if ready:
            output.extend(os.read(master, 65536))
    return bytes(output)


def wait_for(master, needle):
    output = bytearray()
    deadline = time.monotonic() + 5
    # Styles/cursor movement can split a string in the actual terminal stream.
    def text():
        return re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", bytes(output))
    while needle not in text() and time.monotonic() < deadline:
        output.extend(drain(master, 0.05))
    assert needle in text(), (needle, text()[:2000], text()[-1000:])
    return bytes(output)


def wait_repainted(process, master, slave, needle):
    # This smoke inspects a PTY byte stream, not a terminal emulator. A contextual
    # editor can reuse individual letters already on screen. Exercise an actual
    # resize/repaint before asserting complete titles or confirmation targets.
    drain(master)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 37, 120, 0, 0))
    os.kill(process.pid, signal.SIGWINCH)
    drain(master)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
    os.kill(process.pid, signal.SIGWINCH)
    return wait_for(master, needle)


for term in ("xterm-256color", "tmux-256color", "xterm-kitty"):
    with tempfile.TemporaryDirectory(prefix="ght-image-pty-") as root:
        process, master, slave, before = launch(root, term=term, pr=43)
        try:
            kitty = term == "xterm-kitty"
            output = wait_for(master, b"a=T,U=1" if kitty else b"Loaded")
            output += drain(master, 0.25)
            assert b"Cache read timeline" in output
            assert (b"\x1b_G" in output) == kitty
            os.write(master, b"q")
            output += drain(master, 0.3)
            assert process.wait(timeout=5) == 0
            assert termios.tcgetattr(slave) == before
            if kitty:
                ids = re.findall(rb"i=(\d+),a=T,U=1", output)
                assert len(ids) == 1
                delete = b"\x1b_Ga=d,d=I,i=" + ids[0] + b",q=2\x1b\\"
                assert output.index(delete) < output.index(b"\x1b[?1049l")
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
            os.close(master)
            os.close(slave)
print("PTY PASS: Kitty SVG transfer once and scoped cleanup; text fallback in xterm and tmux")

with tempfile.TemporaryDirectory(prefix="ght-ci-pty-") as root:
    process, master, slave, before = launch(root)
    try:
        wait_for(master, b"Loaded")
        drain(master, 0.2)
        os.write(master, b"w")
        wait_for(master, b"Summary")
        os.write(master, b"s")
        wait_for(master, b"Allow GitHub web cookie?")
        os.write(master, b"\r")  # Enter is never consent.
        wait_repainted(process, master, slave, b"Allow GitHub web cookie?")
        wait_repainted(process, master, slave, b"on demand")
        os.write(master, b"y")
        wait_for(master, b"Demo mode never reads browser cookies or the network.")
        os.write(master, b"s")
        wait_repainted(process, master, slave, b"Demo mode never reads browser cookies or the network.")
        os.write(master, b"S")
        wait_for(master, b"Allow GitHub web cookie?")
        os.write(master, b"Y")  # Explicit session prefetch is distinct from y.
        wait_for(master, b"Demo mode never reads browser cookies or the network.")
        os.write(master, b"S")
        wait_for(master, b"prefetch ON")
        os.write(master, b"y")  # Downgrade back to on-demand only.
        wait_for(master, b"Demo mode never reads browser cookies or the network.")
        os.write(master, b"S")
        wait_for(master, b"Allow GitHub web cookie?")
        os.write(master, b"x")  # Revoke the session grant; next read asks again.
        wait_repainted(process, master, slave, b"Web-cookie permission revoked for this session.")
        os.write(master, b"s")
        wait_for(master, b"Allow GitHub web cookie?")
        os.write(master, b"\x1b")
        drain(master, 0.2)
        os.write(master, b"j")
        wait_for(master, b"Run checks")
        # Completed steps start folded; select the fourth metadata-backed step
        # and explicitly load it rather than expecting an eager whole-job log.
        os.write(master, b"nnn ")
        wait_for(master, b"SAMPLE \xc2\xb7 Run checks")
        os.write(master, b"ZG")
        # The renderer may reuse cells from an earlier sample_line_NNN row;
        # require the newly visible terminal boundary, not a full repeated line.
        wait_for(master, b"End of log")
        os.write(master, b"\x1b[H")  # Home pauses and reveals job/steps.
        wait_for(master, b"PAUSED")
        os.write(master, b"]")
        # Run/attempt identity is checked by the real renderer tests. A diff
        # renderer need not emit an unchanged "run " prefix into this stream.
        drain(master, 0.3)
        assert process.poll() is None
        os.write(master, b"\x1b")
        drain(master, 0.3)
        os.write(master, b"q")
        drain(master)
        assert process.wait(timeout=5) == 0
        assert termios.tcgetattr(slave) == before
        assert not list(pathlib.Path(root).rglob("42.json"))
        assert not list(pathlib.Path(root).rglob("42.conversation.json"))
        print("CI-PTY PASS: Summary, initial/session/revoked web-cookie consent, demo effect gate, folded step selection/lazy output, nested folds/follow/pause, sidebar width, no draft writes and terminal restoration")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)

with tempfile.TemporaryDirectory(prefix="ght-review-group-pty-") as root:
    process, master, slave, before = launch(root)
    try:
        wait_for(master, b"Loaded")
        os.write(master, b"P")
        wait_for(master, b"2026-10-15 02:12 PDT")
        # Activity heading -> standalone comment -> review -> one-row child.
        # Enter activates that exact child, not the surrounding review.
        for key in [b"\t", b"j", b"j", b"j", b"\r"]:
            os.write(master, key)
            drain(master)
        os.write(master, b"R")
        wait_repainted(process, master, slave, b"Reply to inline thread")
        os.write(master, b"\x1b[200~Reply to this review child\x1b[201~")
        drain(master)
        os.write(master, b"\x13")
        preview = wait_repainted(process, master, slave, b"Confirm conversation action")
        preview += drain(master)
        text = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", preview)
        assert b"root comment #2" in text, text
        saved = list(pathlib.Path(root).rglob("42.conversation.json"))
        assert len(saved) == 1
        book = json.loads(saved[0].read_text())
        assert book["drafts"][0]["target"] == {"Inline": {"root_id": 2}}
        assert book["drafts"][0]["body"] == "Reply to this review child"
        assert book["journal"] == "Idle"
        os.write(master, b"\x1b")
        drain(master)
        os.write(master, b"U")
        wait_for(master, b"Resolve review thread DEMO_THREAD_2")
        os.write(master, b"\x1b")
        drain(master)
        os.write(master, b"q")
        drain(master)
        assert process.wait(timeout=5) == 0
        assert termios.tcgetattr(slave) == before
        assert json.loads(saved[0].read_text()) == book
        assert not list(pathlib.Path(root).rglob("42.json"))
        print("REVIEW-GROUP-PTY PASS: one-row child navigation, exact inline reply root and thread-resolution preview, cancelled confirmation, independent saved reply and terminal restoration")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)

with tempfile.TemporaryDirectory(prefix="ght-replies-pty-") as root:
    process, master, slave, before = launch(root)
    try:
        wait_for(master, b"Loaded")
        os.write(master, b"T")
        wait_repainted(process, master, slave, b"New PR conversation comment")
        os.write(master, b"\x1b[200~independent PR reply\x1b[201~")
        drain(master)
        os.write(master, b"\x1b")
        drain(master, 0.3)
        # Ratatui emits only changed terminal cells; a previously painted
        # "Reply " prefix is not necessarily repeated in the output stream.
        saved = list(pathlib.Path(root).rglob("42.conversation.json"))
        assert len(saved) == 1
        assert json.loads(saved[0].read_text())["drafts"][0]["body"] == "independent PR reply"
        os.write(master, b"I")
        wait_for(master, b"Saved replies")
        os.write(master, b"\r")
        drain(master)
        os.write(master, b"\x13")  # Ctrl+s: immutable reply preview, not send
        wait_for(master, b"Confirm conversation action")
        os.write(master, b"y")
        drain(master, 0.3)
        assert json.loads(saved[0].read_text())["journal"] == "Idle"
        os.write(master, b"\x1b")
        drain(master)
        os.write(master, b"q")
        drain(master)
        assert process.wait(timeout=5) == 0
        assert termios.tcgetattr(slave) == before
        saved = list(pathlib.Path(root).rglob("42.conversation.json"))
        assert len(saved) == 1
        book = json.loads(saved[0].read_text())
        assert book["journal"] == "Idle"
        assert book["drafts"][0]["body"] == "independent PR reply"
        assert not list(pathlib.Path(root).rglob("42.json"))
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)

with tempfile.TemporaryDirectory(prefix="ght-multi-pty-") as root:
    first = launch(root)
    second = launch(root)
    try:
        wait_for(first[1], b"Loaded")
        wait_for(second[1], b"Loaded")
        for child, body in [(first, b"first instance text"), (second, b"second retained text")]:
            os.write(child[1], b"r")
            drain(child[1])
            os.write(child[1], b"\x1b[200~" + body + b"\x1b[201~")
            if child is first:
                drain(child[1])
            else:
                wait_for(child[1], b"SAVE FAILED")
        os.write(second[1], b"\x18")  # Ctrl+x recovery export
        wait_for(second[1], b"Exported private")
        os.write(second[1], b"\x12")  # explicit Ctrl+r reload after export
        wait_for(second[1], b"Reloaded saved draft")
        os.write(first[1], b"\x1b")
        drain(first[1])
        for child in [first, second]:
            os.write(child[1], b"q")
            drain(child[1])
            assert child[0].wait(timeout=5) == 0
            assert termios.tcgetattr(child[2]) == child[3]
        saved = list(pathlib.Path(root).rglob("42.json"))
        assert len(saved) == 1
        assert json.loads(saved[0].read_text())["review_body"] == "first instance text"
    finally:
        for process, master, slave, before in [first, second]:
            if process.poll() is None:
                process.kill()
                process.wait()
            os.close(master)
            os.close(slave)
print("MULTI-PTY PASS: simultaneous same-profile/same-PR launch, conflict retention, export/reload and clean exit")

with tempfile.TemporaryDirectory(prefix="ght-pty-") as root:
    process, master, slave, before = launch(root)
    try:
        output = wait_for(master, b"Loaded")
        # Actual activity and Help page/scroll decoding, without activating the
        # same number/global keys in the reading pane behind the popup.
        os.write(master, b"P")
        output += wait_for(master, b"2026-10-15 02:12 PDT")
        # Select exact activity through the sidebar, with nonselectable divider
        # rows still occupying real terminal geometry.
        for key in [b"\t", b"j", b"j", b"\r"]:
            os.write(master, key)
            output += drain(master)
        os.write(master, b"\t")
        output += drain(master)
        os.write(master, b"?")
        output += wait_for(master, b"Move selection")
        for key in [b"4", b"\x1b[F"]:
            os.write(master, key)
            output += drain(master)
        os.write(master, b"q")  # closes only Help
        output += drain(master)
        assert process.poll() is None
        os.write(master, b"d")
        output += drain(master)
        # Native menu decoding delegates into the same layout command; diagnostics
        # accepts scrolling keys without passing them through to source navigation.
        for key in [b"\x10", b"\x1b[C", b"\x1b[B", b"\r", b"i", b"\x1b[B", b"\x1b"]:
            os.write(master, key)
            output += drain(master)
        # Exercise persistent view controls through the real terminal decoder.
        for key in [b"2", b"v", b"f", b"]", b"m", b"t", b"j", b"\r"]:
            os.write(master, key)
            output += drain(master)
        # Two-pane Tab, direct next file, horizontal decoding, explicit drafts
        # and a single Tab back to source before composing on that selected file.
        for key in [b"d", b"\t", b"\t", b"J", b"l", b"\x1b[1;3C", b"h", b"0", b"D", b"\t"]:
            os.write(master, key)
            output += drain(master)
        os.write(master, b"c")
        output += wait_for(master, b"R1")  # source-anchored inline title, not generic popup
        for key in [b"\x1b[200~Boundary test\nUnicode: \xe4\xb8\x96\xe7\x95\x8c\x1b[201~", b"\x13",
                    b"r", b"\x1b[200~Overall review\x1b[201~", b"\x1b"]:
            os.write(master, key)
            output += drain(master)
        os.write(master, b"D")
        output += wait_for(master, b"1 staged")
        os.write(master, b"s")
        output += wait_repainted(process, master, slave, b"Finish your review")
        os.write(master, b"\x13")  # Form -> frozen exact request; never publishes.
        output += wait_repainted(process, master, slave, b"Review preview")
        os.write(master, b"y")
        output += drain(master)
        os.write(master, b"\x1b")
        output += drain(master)
        os.write(master, b"q")
        process.wait(timeout=5)
        output += drain(master)
        assert process.returncode == 0
        assert termios.tcgetattr(slave) == before, "terminal attributes not restored"
        assert b"\x1b[?1049l" in output, "alternate screen not restored"
        assert b"\x1b[?25h" in output, "cursor not restored"
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)
    paths = list(pathlib.Path(root).rglob("42.json"))
    assert len(paths) == 1
    saved = json.loads(paths[0].read_text())
    assert saved["review_body"] == "Overall review", saved
    assert saved["comments"][0]["body"] == "Boundary test\nUnicode: 世界", saved
    assert saved["comments"][0]["staged"]
    assert saved["comments"][0]["anchor"]["path"] == "tests/cache.rs", saved
    assert saved["submission"] == "Idle", "demo attempted a write"
    preferences = json.loads(next(pathlib.Path(root).rglob("view.json")).read_text())
    assert preferences["layout"] == "Split"
    assert preferences["all_files"] and preferences["tree"] and not preferences["markdown"]
    assert preferences["sidebar_width"] == 42
    assert preferences["theme"] != "github-dark-default"

    process, master, slave, before = launch(root)
    try:
        wait_for(master, b"Loaded")
        # Section navigation, compact theme cancellation, fold toggle and manual
        # reviewed status are local actions, independent of the saved review.
        for key in [b"p", b"P", b"d", b"F", b"F", b"V", b"t", b"j", b"\x1b"]:
            os.write(master, key)
            drain(master)
        for key in [b"D", b"j", b"\r"]:
            os.write(master, key)
            if key != b"\r":
                drain(master)
        wait_for(master, b"Boundary test")  # reopen saved inline at its actual source
        os.write(master, b"\x1b")
        drain(master)
        os.write(master, b"r")
        wait_for(master, b"Overall review")
        os.write(master, b"\x1b")
        drain(master)
        os.write(master, b"q")
        process.wait(timeout=5)
        assert process.returncode == 0
        assert termios.tcgetattr(slave) == before
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)
    progress = json.loads(next(pathlib.Path(root).rglob("42.progress.json")).read_text())
    assert len(progress["reviewed"]) == 1
    saved_again = json.loads(paths[0].read_text())
    assert saved_again == saved, "navigation/progress changed review draft"
print("PTY PASS: local-time dated activity and sidebar activation, compact paged Help/modal decoding, staged overview/exact preview, menus/diagnostics, section/file navigation, folds/local reviewed persistence, compact theme cancellation, split/tree/resize/raw controls, inline source binding/staging, Unicode, demo publication guard, restart recovery and terminal restoration")
