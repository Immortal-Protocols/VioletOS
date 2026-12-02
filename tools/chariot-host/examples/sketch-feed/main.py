#!/bin/python3
import violet

BASE = "@VIOLET_APP_BASE_URL@"
s = violet.Screen()
canvas = (40, 320, 640, 640)
post = (40, 1040, 300, 150)
latest = (380, 1040, 300, 150)
points = []
drawing = False
message = "Draw one stroke, then post."


def draw():
    s.fill(violet.BACKGROUND)
    s.header("Sketch Feed")
    s.rect(*canvas, violet.PANEL)
    if points:
        s.circle(*points[0], 3, violet.ACCENT)
    for a, b in zip(points, points[1:]):
        s.line(*a, *b, violet.ACCENT, width=6)
    s.button(*post, "Post")
    s.button(*latest, "Latest")
    s.text(40, 1280, message, size=32)
    s.show()


draw()
for event in violet.events():
    if event.focus:
        draw()
    elif event.down and event.inside(*canvas):
        drawing = True
        points = [(event.x, event.y)]
        s.rect(*canvas, violet.PANEL)
        s.circle(event.x, event.y, 3, violet.ACCENT)
        s.show(canvas[1] - 3, canvas[3] + 6)
    elif event.move and drawing and event.inside(*canvas) and len(points) < 300:
        last = points[-1]
        points.append((event.x, event.y))
        s.line(*last, event.x, event.y, violet.ACCENT, width=6)
        s.show(min(last[1], event.y) - 3, abs(last[1] - event.y) + 7)
    elif event.up or event.kind == "blur":
        drawing = False
    elif event.down and (event.inside(*post) or event.inside(*latest)):
        try:
            if event.inside(*post) and points:
                stroke = ";".join("%d,%d" % p for p in points)
                status, _ = violet.https_request("POST", BASE + "/items", stroke.encode(), "text/plain")
                if status != 201:
                    raise ValueError("post failed")
                message = "Posted."
            elif event.inside(*latest):
                status, data = violet.https_request("GET", BASE + "/items.txt")
                if status != 200:
                    raise ValueError("load failed")
                first = data.decode().splitlines()[:1]
                loaded = [tuple(map(int, p.split(","))) for p in first[0].split(";")] if first else []
                if len(loaded) > 300 or any(len(p) != 2 or not (40 <= p[0] < 680 and 320 <= p[1] < 960) for p in loaded):
                    raise ValueError("invalid sketch")
                points = loaded
                message = "Latest sketch" if points else "No sketches yet."
            else:
                message = "Draw a stroke first."
        except PermissionError:
            message = "Network permission denied."
        except (OSError, ValueError):
            message = "Couldn’t share this sketch. Try again."
        draw()
