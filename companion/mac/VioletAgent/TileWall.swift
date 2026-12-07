import SwiftUI

/// The older tile look, now drawn in Violet's values (VioletTheme.swift): parts on the dark ground, square corners.
enum TileWall {
    static let ground = Violet.ground
    static let tile = Violet.fill
    static let stone = Violet.fill2
    static let ink = Violet.ink
    static let muted = Violet.inkSoft
    static let signal = Violet.accent
    static let gap: CGFloat = 8
    static let shape = RoundedRectangle(cornerRadius: 0)
}

/// Gives the tiles a common height while reserving a predictable width for each.
/// A single visible tile takes the whole row.
struct TileWallRow: Layout {
    var firstFraction: CGFloat = 0.5

    private func widths(_ width: CGFloat, count: Int) -> [CGFloat] {
        guard count == 2 else { return Array(repeating: width, count: count) }
        let available = max(0, width - TileWall.gap)
        return [available * firstFraction, available * (1 - firstFraction)]
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? subviews.reduce(0) { $0 + $1.sizeThatFits(.unspecified).width }
            + CGFloat(max(0, subviews.count - 1)) * TileWall.gap
        let height = zip(subviews, widths(width, count: subviews.count)).map { view, column in
            view.sizeThatFits(ProposedViewSize(width: column, height: nil)).height
        }.max() ?? 0
        return CGSize(width: width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (view, width) in zip(subviews, widths(bounds.width, count: subviews.count)) {
            view.place(at: CGPoint(x: x, y: bounds.minY), anchor: .topLeading,
                       proposal: ProposedViewSize(width: width, height: bounds.height))
            x += width + TileWall.gap
        }
    }
}

/// Kept for the older screens: a Violet key, the plain action in ink reversed.
struct TileWallButton: ButtonStyle {
    var primary = false

    func makeBody(configuration: Configuration) -> some View {
        VioletKey(kind: primary ? .ink : .quiet).makeBody(configuration: configuration)
    }
}

enum TileWallGlyph: View {
    case leaf, score, checklist, codex, share, waveform, send

    private var pixels: [String] {
        switch self {
        case .leaf:
            ["........###", ".....######", "...########", "..########.", ".#########.",
             ".####.###..", ".###.###...", "..#.###....", "...###.....", "..##.......", ".#........."]
        case .score:
            ["###...###", "..#.....#", "###.#.###", "#.....#..", "###...###",
             ".........", "..#...#..", ".###.###.", "..#...#.."]
        case .checklist:
            ["...#######.", "..##.....##", ".##.######.", "##.........", ".##.######.",
             "..##.......", "...#######.", "...........", ".#########."]
        case .codex:
            ["....###....", "..#######..", ".##.....##.", ".#.......#.", "##.##....##",
             "##...#...##", "##.##.##.##", ".#.......#.", ".##.....##.", "..#######..", "....###...."]
        case .share:
            ["....###....", "...#####...", "...#####...", "....###....", "....#.#....",
             "...#...#...", "..#.....#..", ".###...###.", "#####.#####", "#####.#####", ".###...###."]
        case .waveform:
            [".....#.....", "...#.#.....", "...#.#.#...", ".#.#.#.#.#.", ".#.#.#.#.#.",
             ".#.#.#.#.#.", "...#.#.#...", ".....#.#...", ".....#....."]
        case .send:
            ["..........#", "........###", ".....###..#", "..###....#.", "##....##.#.",
             "..#.##..#..", "...#...#...", "....#.#....", "....##.....", "....#......"]
        }
    }

    var body: some View {
        Canvas { context, size in
            let rows = pixels
            let columns = rows.map(\.count).max() ?? 1
            let step = min(size.width / CGFloat(columns), size.height / CGFloat(rows.count))
            let x = (size.width - CGFloat(columns) * step) / 2
            let y = (size.height - CGFloat(rows.count) * step) / 2
            let diameter = step * 0.68
            var dots = Path()
            for (row, line) in rows.enumerated() {
                for (column, pixel) in line.enumerated() where pixel == "#" {
                    dots.addEllipse(in: CGRect(x: x + (CGFloat(column) + 0.16) * step,
                                               y: y + (CGFloat(row) + 0.16) * step,
                                               width: diameter, height: diameter))
                }
            }
            context.fill(dots, with: .color(TileWall.muted))
        }
        .accessibilityHidden(true)
    }
}
