#!/bin/python3
# Judge fixture, built by the local model in a walkthrough run:
# the card itself is tapped to turn it, and a line of words says so ("Tap the card to flip it").
"""Spanish Flashcards: tap a card to flip it, then mark it known or for review."""
import random
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, WHITE, rgb

DECK = [
    ("hola", "hello"), ("gracias", "thank you"), ("por favor", "please"), ("adios", "goodbye"),
    ("si", "yes"), ("no", "no"), ("agua", "water"), ("pan", "bread"), ("casa", "house"),
    ("perro", "dog"), ("gato", "cat"), ("libro", "book"), ("amigo", "friend"), ("familia", "family"),
    ("escuela", "school"), ("comida", "food"), ("leche", "milk"), ("vino", "wine"), ("sol", "sun"),
    ("luna", "moon"), ("dia", "day"), ("noche", "night"), ("tiempo", "time"), ("trabajo", "work"),
    ("dinero", "money"), ("amor", "love"), ("paz", "peace"), ("vida", "life"), ("muerte", "death"),
    ("feliz", "happy"), ("triste", "sad"), ("grande", "big"), ("pequeno", "small"), ("bueno", "good"),
    ("malo", "bad"), ("rapido", "fast"), ("lento", "slow"), ("caliente", "hot"), ("frio", "cold"),
    ("nuevo", "new"), ("viejo", "old"), ("blanco", "white"), ("negro", "black"), ("rojo", "red"),
    ("azul", "blue"), ("verde", "green"), ("amarillo", "yellow"), ("rosa", "pink"), ("naranja", "orange"),
    ("mano", "hand"), ("pie", "foot"), ("ojo", "eye"), ("oreja", "ear"), ("nariz", "nose"),
    ("boca", "mouth"), ("corazon", "heart"), ("cabeza", "head"), ("cuerpo", "body"), ("brazo", "arm"),
    ("pierna", "leg"), ("pelo", "hair"), ("piel", "skin"), ("sangre", "blood"), ("hueso", "bone"),
    ("nino", "child"), ("nina", "girl"), ("hombre", "man"), ("mujer", "woman"), ("padre", "father"),
    ("madre", "mother"), ("hermano", "brother"), ("hermana", "sister"), ("hijo", "son"), ("hija", "daughter"),
    ("abuelo", "grandfather"), ("abuela", "grandmother"), ("tio", "uncle"), ("tia", "aunt"), ("primo", "cousin"),
    ("nieto", "grandson"), ("nieta", "granddaughter"), ("pajaro", "bird"), ("pez", "fish"), ("caballo", "horse"),
    ("vaca", "cow"), ("cerdo", "pig"), ("oveja", "sheep"), ("gallina", "hen"), ("conejo", "rabbit"),
    ("raton", "mouse"), ("serpiente", "snake"), ("tigre", "tiger"), ("leon", "lion"), ("elefante", "elephant"),
    ("mono", "monkey"), ("oso", "bear"), ("lobo", "wolf"), ("zorro", "fox"), ("ciervo", "deer"),
    ("jirafa", "giraffe"), ("pinguino", "penguin"), ("delfin", "dolphin"), ("ballena", "whale"), ("tiburon", "shark"),
    ("tortuga", "turtle"), ("cocodrilo", "crocodile"), ("aguila", "eagle"), ("buho", "owl"), ("cuervo", "crow"),
    ("paloma", "dove"), ("abeja", "bee"), ("mariposa", "butterfly"), ("hormiga", "ant"), ("arana", "spider"),
    ("mosquito", "mosquito"), ("flor", "flower"), ("arbol", "tree"), ("hoja", "leaf"), ("raiz", "root"),
    ("rama", "branch"), ("tronco", "trunk"), ("semilla", "seed"), ("fruta", "fruit"), ("manzana", "apple"),
    ("platano", "banana"), ("uva", "grape"), ("cereza", "cherry"), ("fresa", "strawberry"), ("sandia", "watermelon"),
    ("melon", "melon"), ("pina", "pineapple"), ("mango", "mango"), ("papaya", "papaya"), ("limon", "lemon"),
    ("tomate", "tomato"), ("cebolla", "onion"), ("ajo", "garlic"), ("zanahoria", "carrot"), ("patata", "potato"),
    ("pepino", "cucumber"), ("pimiento", "pepper"), ("lechuga", "lettuce"), ("espinaca", "spinach"), ("col", "cabbage"),
    ("brocoli", "broccoli"), ("maiz", "corn"), ("arroz", "rice"), ("trigo", "wheat"), ("avena", "oats"),
    ("lenteja", "lentil"), ("garbanzo", "chickpea"), ("frijol", "bean"), ("pasta", "pasta"), ("queso", "cheese"),
    ("mantequilla", "butter"), ("yogur", "yogurt"), ("crema", "cream"), ("miel", "honey"), ("azucar", "sugar"),
    ("sal", "salt"), ("pimienta", "pepper"), ("aceite", "oil"), ("vinagre", "vinegar"), ("cafe", "coffee"),
    ("te", "tea"), ("jugo", "juice"), ("cerveza", "beer"), ("sopa", "soup"), ("ensalada", "salad"),
    ("carne", "meat"), ("pollo", "chicken"), ("pescado", "fish"), ("huevo", "egg"), ("jamon", "ham"),
    ("salchicha", "sausage"), ("tocino", "bacon"), ("pavo", "turkey"), ("cordero", "lamb"), ("ternera", "beef"),
    ("mariscos", "seafood"), ("camaron", "shrimp"), ("langosta", "lobster"), ("pulpo", "octopus"), ("calamar", "squid"),
    ("almeja", "clam"), ("mejillon", "mussel"), ("cangrejo", "crab"), ("atun", "tuna"), ("salmon", "salmon"),
    ("bacalao", "cod"), ("trucha", "trout"), ("lubina", "sea bass"), ("caballa", "mackerel"), ("sardina", "sardine"),
    ("mar", "sea"), ("oceano", "ocean"), ("rio", "river"), ("lago", "lake"), ("playa", "beach"),
    ("montana", "mountain"), ("valle", "valley"), ("desierto", "desert"), ("bosque", "forest"), ("pradera", "meadow"),
    ("campo", "field"), ("huerto", "garden"), ("jardin", "garden"), ("parque", "park"), ("ciudad", "city"),
    ("pueblo", "town"), ("aldea", "village"), ("calle", "street"), ("carretera", "road"), ("puente", "bridge"),
    ("ferrocarril", "railway"), ("tren", "train"), ("autobus", "bus"), ("coche", "car"), ("camion", "truck"),
    ("moto", "motorcycle"), ("bicicleta", "bicycle"), ("avion", "airplane"), ("barco", "boat"), ("yate", "yacht"),
    ("submarino", "submarine"), ("helicoptero", "helicopter"), ("globo", "balloon"), ("metro", "subway"),
    ("taxi", "taxi"), ("patinete", "scooter"), ("carro", "cart"), ("auto", "car"), ("autobus", "bus"),
]

CARD = (60, 300, 600, 560)
BTN_KNOWN = (60, 900, 280, 130)
BTN_REVIEW = (380, 900, 280, 130)
BTN_SHUFFLE = (60, 1060, 280, 110)
BTN_RESET = (380, 1060, 280, 110)
PROG = (60, 1200, 600, 90)
COUNTER = (60, 1310, 600, 70)


def new_state():
    """Return a fresh state dict: shuffled order, current index, flipped flag, marks."""
    order = list(range(len(DECK)))
    random.shuffle(order)
    return {"order": order, "idx": 0, "flipped": False, "marks": {}, "known": 0, "review": 0}


def current_card(state):
    """Return the (spanish, english) pair for the current card."""
    return DECK[state["order"][state["idx"]]]


def flip_card(state):
    """Toggle the flipped flag of the current card."""
    state["flipped"] = not state["flipped"]


def mark_card(state, kind):
    """Mark the current card as known or review, advance to the next card, reset flip."""
    key = str(state["order"][state["idx"]])
    if state["marks"].get(key) == kind:
        return
    if state["marks"].get(key) == "known":
        state["known"] -= 1
    elif state["marks"].get(key) == "review":
        state["review"] -= 1
    state["marks"][key] = kind
    if kind == "known":
        state["known"] += 1
    else:
        state["review"] += 1
    state["idx"] = (state["idx"] + 1) % len(state["order"])
    state["flipped"] = False


def shuffle_deck(state):
    """Shuffle the order and reset progress."""
    state["order"] = list(range(len(DECK)))
    random.shuffle(state["order"])
    state["idx"] = 0
    state["flipped"] = False
    state["marks"] = {}
    state["known"] = 0
    state["review"] = 0


def reset_deck(state):
    """Clear all marks and reset progress, keeping the current order."""
    state["idx"] = 0
    state["flipped"] = False
    state["marks"] = {}
    state["known"] = 0
    state["review"] = 0


def hit(rect, x, y):
    """True when point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(CARD, x, y):
        flip_card(state)
    elif hit(BTN_KNOWN, x, y):
        mark_card(state, "known")
    elif hit(BTN_REVIEW, x, y):
        mark_card(state, "review")
    elif hit(BTN_SHUFFLE, x, y):
        shuffle_deck(state)
    elif hit(BTN_RESET, x, y):
        reset_deck(state)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Spanish Flashcards")
    spanish, english = current_card(state)
    x, y, w, h = CARD
    s.rect(x, y, w, h, PANEL, radius=28)
    s.rect(x, y, w, h, ACCENT if state["flipped"] else rgb(40, 40, 60), radius=28)
    s.rect(x + 8, y + 8, w - 16, h - 16, PANEL if not state["flipped"] else rgb(40, 40, 60), radius=22)
    if state["flipped"]:
        s.text_center(x, y + 120, w, english, size=64, bold=True, color=WHITE, bg=rgb(40, 40, 60))
        s.text_center(x, y + 260, w, "Spanish: " + spanish, size=32, color=MUTED, bg=rgb(40, 40, 60))
    else:
        s.text_center(x, y + 120, w, spanish, size=64, bold=True, color=WHITE, bg=rgb(40, 40, 60))
        s.text_center(x, y + 260, w, "Tap to see English", size=32, color=MUTED, bg=rgb(40, 40, 60))
    s.text_center(0, 290, 720, "Card %d of %d" % (state["idx"] + 1, len(state["order"])), size=32, color=MUTED)
    s.button(*BTN_KNOWN, "Know it", bg=GREEN, ink=WHITE, size=40)
    s.button(*BTN_REVIEW, "Review", bg=RED, ink=WHITE, size=40)
    s.button(*BTN_SHUFFLE, "Shuffle", bg=PANEL, ink=INK, size=36)
    s.button(*BTN_RESET, "Reset", bg=PANEL, ink=INK, size=36)
    total = len(state["order"])
    known = state["known"]
    review = state["review"]
    remaining = total - known - review
    s.text_center(0, 1210, 720, "Known: %d   Review: %d   Left: %d" % (known, review, remaining), size=32, color=INK)
    s.text_center(0, 1320, 720, "Tap the card to flip it", size=24, color=MUTED)
    s.show()


def main():
    state = violet.load("spanishfc", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("spanishfc", state)
            draw(s, state)


if __name__ == "__main__":
    main()
