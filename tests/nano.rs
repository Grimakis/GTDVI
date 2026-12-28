// Each PTY update is followed by DSR so the timing includes consumption
// of the whole update.
use super::*;
use model100_core::CPU_CLOCK_HZ;

fn update(m: &mut Machine, data: &[u8], unpaced: bool, rts: bool) -> (u128, Vec<u8>, u64, u64) {
    let wire = [data, b"\x1b[6n"].concat();
    let (reads, lost, full) = m.audit_counts();
    let capacity = m.serial_input_space();
    // Keep queued bytes in flight after RTS drops. ANSI redraws can
    // spend longer than one receive buffer's worth of time in DCH.
    let limit: usize = if rts { 48 } else { 10 };
    let mut pos = 0;
    let mut answer = Vec::new();
    let mut paused = rts && m.rts_paused();
    let start = m.cycles();
    let mut out = [0; 64];
    let mut idle = 0;
    loop {
        if !paused {
            let queued = capacity - m.serial_input_space();
            let end = wire.len().min(pos + limit.saturating_sub(queued));
            pos += m.receive_serial(&wire[pos..end]);
        }
        run(m, 512);
        let count = m.read_serial(&mut out);
        if rts {
            paused = m.rts_paused();
            answer.extend_from_slice(&out[..count]);
        } else {
            for &ch in &out[..count] {
                match ch {
                    19 => paused = true,
                    17 => paused = false,
                    _ => answer.push(ch),
                }
            }
        }
        if pos == wire.len() && !m.serial_input_pending() && !paused && answer.ends_with(b"R") {
            break;
        }
        // With flow disabled the status request itself may be lost.
        if unpaced && pos == wire.len() && !m.serial_input_pending() && m.peek_memory(0xff86) == 0 {
            idle += 1;
            if idle >= 1000 {
                break;
            }
        } else {
            idle = 0;
        }
        assert!(
            m.cycles() - start < 30 * CPU_CLOCK_HZ as u128,
            "nano timeout {pos} of {} {answer:?}",
            wire.len()
        );
    }
    let (nr, nl, nf) = m.audit_counts();
    assert_eq!(nr - reads + nl - lost + nf - full, wire.len() as u64);
    (
        (m.cycles() - start) * 1_000_000 / CPU_CLOCK_HZ as u128,
        answer,
        nl - lost,
        nf - full,
    )
}

pub(super) fn steps(profile: &str) -> impl Iterator<Item = (Vec<u8>, &'static [u8])> {
    let capture = fs::read_to_string(format!("nano/{profile}.hex")).unwrap();
    assert_eq!(capture.lines().count(), 12);
    let steps: Vec<_> = capture
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let data: Vec<_> = (0..line.len())
                .step_by(2)
                .map(|k| u8::from_str_radix(&line[k..k + 2], 16).unwrap())
                .collect();
            let cursor = if i <= 5 {
                &b"\x1b[21;1R"[..]
            } else {
                b"\x1b[2;1R"
            };
            (data, cursor)
        })
        .collect();
    steps.into_iter()
}

pub(super) fn screen(m: &Machine, i: usize, frame: &mut Vec<u8>) -> (&'static str, usize, bool) {
    let text = m.dvi().unwrap().text();
    let (action, first) = match i {
        0 => ("open", 1),
        1..=5 => ("down", 1 + i),
        6 => ("reposition", 6),
        7..=10 => ("up", 12 - i),
        _ => ("page", 20),
    };
    let mut wrong = 0;
    for row in 0..20 {
        let n = first + row;
        let body = "The quick brown fox jumps over the lazy dog. 0123456789 ABCDEFGHIJKL";
        let (a, b) = body.split_at(n % 68);
        let expected = format!("{n:03} {b}{a}        ");
        assert_eq!(expected.len(), 80);
        wrong += text[(row + 1) * 80..(row + 2) * 80]
            .iter()
            .zip(expected.bytes())
            .filter(|(x, y)| **x != *y)
            .count();
    }
    let bars = [&text[..80], &text[22 * 80..25 * 80]].concat();
    if i == 0 {
        *frame = bars.clone();
    }
    (action, wrong, *frame == bars)
}

pub(super) fn start(fixed: Machine, firmware: &Path) {
    println!(
        "rom\tbaud\tterm\tstep\taction\tbytes\tus\twrong_body_cells\tframe_ok\tcursor\toverruns\tfull\tmode\tstat"
    );
    let mut failed = 0;
    for mode in ['a', 'v'] {
        let mut boot = fixed.clone();
        boot_dvi(&mut boot, firmware);
        check_disk(&boot);
        press(&mut boot, 6, 7);
        command(&mut boot, "CALL63012");
        let cases = SERIAL_CASES.into_iter().map(|(baud, flow)| (baud, flow, false));
        for (baud, flow, rts) in cases.chain([(9600, true, true)]) {
            let stat = if rts { "88N1H" } else { serial_stat(baud, flow) };
            // Only unrestricted 9600 is diagnostic. Require lossless
            // editor output at 4800 both with and without XON/XOFF.
            let unpaced = baud == 9600 && !flow;
            let mut term = boot.clone();
            connect_stat(&mut term, mode, baud, flow);
            term.set_serial_line(Some(
                SerialLineSettings::new(baud, 8, SerialParity::None, 1).unwrap(),
            ));
            if term.peek_memory(0xf63d) == 0 {
                press(&mut term, 6, 5);
            }
            if rts {
                run(&mut term, 1_000_000);
                hardware(&mut term);
            }
            frozen_scroll(&term, rts);
            for profile in ["ansi", "vt100"] {
                let mut m = term.clone();
                let mut frame = vec![];
                for (i, (data, cursor)) in steps(profile).enumerate() {
                    let (us, reply, lost, full) = update(&mut m, &data, unpaced, rts);
                    let (action, wrong, ok) = screen(&m, i, &mut frame);
                    println!(
                        "GTDVI\t{baud}\t{profile}\t{i}\t{action}\t{}\t{us}\t{wrong}\t{ok}\t{}\t{lost}\t{full}\t{mode}\t{stat}",
                        data.len(),
                        escaped(&reply)
                    );
                    if !unpaced
                        && (reply != cursor || wrong > 0 || !ok || lost + full > 0)
                    {
                        failed += 1;
                    }
                }
            }
        }
    }
    assert_eq!(failed, 0);
}
// The hidden live screen must protect both the editor footer and LABEL.
// Editing a partial region must not append document lines to history.
fn frozen_scroll(term: &Machine, rts: bool) {
    let mut m = term.clone();
    let opening = b"\x1b[2J\x1b[Htitle\x1b[3;1Hrow3\x1b[4;1Hrow4\x1b[5;1Hfooter";
    let scroll = b"\x1b[2;4r\x1b[4;1H\nnew\x1b[2;1H\x1bMtop";
    let (_, _, lost, full) = update(&mut m, opening, false, rts);
    assert_eq!(lost + full, 0);
    let mut live = m.clone();
    let (_, _, lost, full) = update(&mut live, scroll, false, rts);
    assert_eq!(lost + full, 0);
    expect_cells(&live, 2, 1, b"top");
    expect_cells(&live, 3, 1, b"row3");
    expect_cells(&live, 4, 1, b"row4");
    expect_cells(&live, 5, 1, b"footer");
    history_toggle(&mut m);
    key(&mut m, '4');
    run(&mut m, 4_000_000);
    history_allocation(&m, 4096);
    let mut recording = m.clone();
    update(&mut recording, scroll, false, rts);
    assert_eq!(recording.peek_memory(H_COUNT), 0);
    assert_eq!(host_screen(&recording), host_screen(&live));
    history_toggle(&mut m);
    assert!(lcd(&m).contains("F5 Live"));
    let frozen = m.dvi().unwrap().text().to_vec();
    let (_, _, lost, full) = update(&mut m, scroll, false, rts);
    assert_eq!(lost + full, 0);
    assert_eq!(m.dvi().unwrap().text(), frozen);
    history_toggle(&mut m);
    assert_eq!(host_screen(&m), host_screen(&live));
}
