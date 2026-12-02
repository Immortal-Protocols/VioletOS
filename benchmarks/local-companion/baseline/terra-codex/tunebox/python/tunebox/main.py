#!/bin/python3
"""Tunebox: two small original melodies made from synthesized tones."""
import math
import struct
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

RATE = 48000
CHUNK = 1920  # 40 ms, keeping queued audio and touch latency short
TRACKS = (
    ("Morning Steps", ((392, .20), (440, .20), (523.25, .30), (440, .15), (587.33, .35), (523.25, .30))),
    ("Moonlit Circuit", ((329.63, .25), (493.88, .15), (440, .25), (369.99, .25), (293.66, .35), (329.63, .30))),
)
PLAY = (60, 900, 600, 180)
NEXT = (60, 1140, 600, 150)


def synth(track, start, count):
    """Generate interleaved signed 16-bit stereo frames, looping the melody."""
    notes = TRACKS[track][1]
    lengths = [int(duration * RATE) for _, duration in notes]
    total = sum(lengths)
    out = bytearray()
    for frame in range(start, start + count):
        pos = frame % total
        for (frequency, _), length in zip(notes, lengths):
            if pos < length:
                break
            pos -= length
        # A short envelope avoids clicks at note boundaries.
        envelope = min(1.0, pos / 240, (length - pos) / 240)
        sample = int(10000 * envelope * math.sin(2 * math.pi * frequency * pos / RATE))
        out.extend(struct.pack('<hh', sample, sample))
    return bytes(out)


class Player:
    def __init__(self, output=violet.play):
        self.track = 0
        self.playing = False
        self.position = 0
        self.output = output

    def toggle(self):
        self.playing = not self.playing

    def next(self):
        self.track = (self.track + 1) % len(TRACKS)
        self.position = 0

    def tick(self):
        if self.playing:
            self.output(synth(self.track, self.position, CHUNK))
            self.position += CHUNK


def draw(screen, player):
    screen.fill(BACKGROUND)
    screen.header("Tunebox")
    screen.rect(60, 300, 600, 460, PANEL, radius=32)
    screen.text_center(60, 370, 600, "NOW PLAYING" if player.playing else "SELECTED TRACK", size=32, color=MUTED, bg=PANEL)
    screen.text_center(60, 500, 600, TRACKS[player.track][0], size=48, color=INK, bold=True, bg=PANEL)
    screen.text_center(60, 620, 600, "%d / %d" % (player.track + 1, len(TRACKS)), size=32, color=MUTED, bg=PANEL)
    screen.button(*PLAY, "Pause" if player.playing else "Play", bg=ACCENT, ink=BLACK, size=48)
    screen.button(*NEXT, "Next", size=40)
    screen.show()


def main():
    screen = violet.Screen()
    player = Player()
    draw(screen, player)
    for event in violet.events(timeout=0.04):
        if event is None:
            player.tick()
        elif event.focus:
            draw(screen, player)
        elif event.kind == "blur":
            player.playing = False
        elif event.down and event.inside(*PLAY):
            player.toggle()
            draw(screen, player)
        elif event.down and event.inside(*NEXT):
            player.next()
            draw(screen, player)


if __name__ == '__main__':
    main()
