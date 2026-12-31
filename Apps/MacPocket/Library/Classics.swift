import Foundation

/// MacPocket's Top 25: what to look out on your shelves. It's a guide, not
/// a shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let developer: String
    let genre: String
    let blurb: String
    /// What else it's been called: elsewhere, or for short.
    var also: [String] = []
    let hue: Double
    /// When to play it.
    var goodFor = "a quick go"
    var id: Int { rank }

    private static func plain(_ s: String) -> String { s.lowercased().replacingOccurrences(of: "&", with: "and").filter { $0.isLetter || $0.isNumber } }
    private static let byName: [String: Classic] = Dictionary(all.flatMap { c in ([c.title] + c.also).map { (plain($0), c) } }, uniquingKeysWith: { a, _ in a })

    /// By a file's name, or by what the cartridge calls itself.
    static func matching(title: String, header: String?) -> Classic? {
        byName[plain(title)] ?? header.flatMap { byName[plain($0)] }
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "SNK vs. Capcom: The Match of the Millennium", year: 1999, developer: "SNK", genre: "Fighting", blurb: "Two companies’ fighters meet for the first time, squashed, wide-eyed and with every move they came with. The reason to own the console.", also: ["SNK vs. Capcom - The Match of the Millennium", "SNK vs. Capcom - Match of the Millennium", "SNK vs Capcom - The Match of the Millennium"], hue: 0.98, goodFor: "an evening’s rivalry"),
        .init(rank: 2, title: "Card Fighters’ Clash", year: 1999, developer: "SNK", genre: "Card battles", blurb: "Three hundred cards, two companies, and people to beat all over town. It came in two versions, for swapping. You’ll say one more round, and mean six.", also: ["SNK vs. Capcom - Card Fighters' Clash", "SNK vs. Capcom - Card Fighters' Clash - SNK Version", "SNK vs. Capcom - Card Fighters' Clash - Capcom Version", "SNK vs. Capcom - Card Fighters Clash", "SNK vs. Capcom - Card Fighters Clash - SNK Version", "SNK vs. Capcom - Card Fighters Clash - Capcom Version", "Card Fighters' Clash"], hue: 0.6, goodFor: "a long journey"),
        .init(rank: 3, title: "Metal Slug: 2nd Mission", year: 2000, developer: "SNK", genre: "Run and gun", blurb: "Everything the first one was, with more to shoot, more ways through, and two soldiers to choose from.", also: ["Metal Slug - 2nd Mission", "Metal Slug 2nd Mission"], hue: 0.11, goodFor: "a commute"),
        .init(rank: 4, title: "Sonic the Hedgehog Pocket Adventure", year: 1999, developer: "SNK", genre: "Platform", blurb: "Blue, and in a hurry. It borrows its places from the second one and its tunes from the third, and never drops a step.", also: ["Sonic the Hedgehog - Pocket Adventure", "Sonic Pocket Adventure"], hue: 0.57, goodFor: "a commute"),
        .init(rank: 5, title: "The King of Fighters R-2", year: 1999, developer: "SNK", genre: "Fighting", blurb: "Teams of three, two buttons, and the stick clicking away underneath. Hold a button longer to hit harder: it works beautifully.", also: ["King of Fighters R-2, The", "King of Fighters R-2"], hue: 0.03, goodFor: "a quick go"),
        .init(rank: 6, title: "Neo Turf Masters", year: 1999, developer: "SNK", genre: "Golf", blurb: "Golf without the walking. Pick a club, mind the wind, and be done with a round before the kettle’s boiled.", also: ["Big Tournament Golf", "Neo Turf Masters"], hue: 0.33, goodFor: "a quiet moment"),
        .init(rank: 7, title: "Samurai Shodown! 2", year: 1999, developer: "SNK", genre: "Fighting", blurb: "Slow, tense and over in one good cut. And there are cards to win, which change how you fight.", also: ["Samurai Shodown! 2 - Pocket Fighting Series", "Samurai Spirits! 2", "Samurai Shodown 2"], hue: 0.09, goodFor: "a steady hand"),
        .init(rank: 8, title: "Faselei!", year: 1999, developer: "Sacnoth", genre: "Strategy", blurb: "Giant machines, and everybody plans their moves before anybody makes them. Few people ever saw a copy, and those who did still talk about it.", also: ["Faselei"], hue: 0.45, goodFor: "a rainy afternoon"),
        .init(rank: 9, title: "The Last Blade: Beyond the Destiny", year: 2000, developer: "SNK", genre: "Fighting", blurb: "Swords at the end of an age. It’s the most handsome fighter here, and the one with the most to find in it.", also: ["Last Blade, The - Beyond the Destiny", "The Last Blade - Beyond the Destiny", "Last Blade, The", "The Last Blade"], hue: 0.76, goodFor: "an evening’s rivalry"),
        .init(rank: 10, title: "Metal Slug: 1st Mission", year: 1999, developer: "SNK", genre: "Run and gun", blurb: "A tank with legs like springs, prisoners to untie, and what happens next depends on whether you’re caught.", also: ["Metal Slug - 1st Mission", "Metal Slug 1st Mission"], hue: 0.14, goodFor: "a commute"),
        .init(rank: 11, title: "Dark Arms: Beast Buster 1999", year: 1999, developer: "SNK", genre: "Action role-playing", blurb: "Hunt monsters by night, and feed them to your gun until it turns into something worse.", also: ["Dark Arms - Beast Buster 1999", "Dark Arms"], hue: 0.8, goodFor: "after dark"),
        .init(rank: 12, title: "Puyo Pop", year: 1999, developer: "Compile", genre: "Puzzle", blurb: "Four the same colour and they’re gone. Set off six in a row, and somebody else has a terrible day.", also: ["Puyo Puyo 2", "Puyo Pop", "Puyo Puyo Tsuu"], hue: 0.42, goodFor: "a quick go"),
        .init(rank: 13, title: "SNK Gals’ Fighters", year: 2000, developer: "Yumekobo", genre: "Fighting", blurb: "A tournament with no men in it but one, who isn’t fooling anybody. It’s far better than it needed to be.", also: ["SNK Gals' Fighters", "Gals' Fighters", "Gals Fighters"], hue: 0.9, goodFor: "a quick go"),
        .init(rank: 14, title: "Fatal Fury: First Contact", year: 1999, developer: "SNK", genre: "Fighting", blurb: "Real Bout, folded up small. Mind the edge of the ring.", also: ["Fatal Fury F-Contact - Pocket Fighting Series", "Fatal Fury - First Contact", "Garou Densetsu - First Contact", "Fatal Fury F-Contact"], hue: 0.01, goodFor: "a quick go"),
        .init(rank: 15, title: "Bust-A-Move Pocket", year: 1999, developer: "Taito", genre: "Puzzle", blurb: "Two small dragons, a great many bubbles, and one bounce off the wall that you’ll remember all day.", also: ["Puzzle Bobble Mini", "Bust-A-Move Pocket"], hue: 0.52, goodFor: "a quiet moment"),
        .init(rank: 16, title: "Pac-Man", year: 1999, developer: "Namco", genre: "Maze", blurb: "The real thing, on a screen it nearly fits. It came with a little ring to make the stick go only four ways.", also: ["Pac Man", "Pacman"], hue: 0.15, goodFor: "a quick go"),
        .init(rank: 17, title: "Biomotor Unitron", year: 1999, developer: "Yumekobo", genre: "Role-playing", blurb: "Go down a dungeon that’s different each time, come up with parts, and build a better robot to go down with.", also: ["Bio Motor Unitron"], hue: 0.28, goodFor: "a long journey"),
        .init(rank: 18, title: "Dive Alert", year: 1999, developer: "Sacnoth", genre: "Submarines", blurb: "The world’s mostly sea, and all you have is sonar. In two versions, one for each of its heroes.", also: ["Dive Alert - Becky's Version", "Dive Alert - Matt's Version"], hue: 0.55, goodFor: "a rainy afternoon"),
        .init(rank: 19, title: "Magical Drop Pocket", year: 1999, developer: "Data East", genre: "Puzzle", blurb: "Snatch the bubbles down, throw them back up in threes, and try not to look at how close they’re getting.", also: ["Magical Drop Pocket"], hue: 0.85, goodFor: "a quick go"),
        .init(rank: 20, title: "Evolution: Eternal Dungeons", year: 2000, developer: "Sting", genre: "Role-playing", blurb: "An inventor with a mechanical hand on his back and a family debt to pay off, one ruin at a time.", also: ["Evolution - Eternal Dungeons"], hue: 0.07, goodFor: "a long journey"),
        .init(rank: 21, title: "Ogre Battle Gaiden", year: 2000, developer: "SNK", genre: "Strategy", blurb: "A quiet chapter from a big story, about a prince with armies to move and people to win over. In Japanese only.", also: ["Densetsu no Ogre Battle Gaiden - Zenobia no Ouji", "Densetsu no Ogre Battle Gaiden - Zenobia no Oji", "Ogre Battle Gaiden - Prince of Zenobia"], hue: 0.66, goodFor: "a rainy afternoon"),
        .init(rank: 22, title: "Cotton", year: 2000, developer: "Success", genre: "Shooter", blurb: "A small witch with a large sweet tooth, on a broom. She’ll save the world if there’s candy in it.", also: ["Cotton - Fantastic Night Dreams"], hue: 0.72, goodFor: "after dark"),
        .init(rank: 23, title: "Rockman Battle & Fighters", year: 2000, developer: "Capcom", genre: "Action", blurb: "Only the bosses, one after another, from two arcade games that hardly left Japan.", also: ["Rockman - Battle & Fighters", "Rockman Battle and Fighters"], hue: 0.6, goodFor: "a quick go"),
        .init(rank: 24, title: "Baseball Stars Color", year: 1999, developer: "SNK", genre: "Baseball", blurb: "Big swings, daft teams, and a pitch you can bend round a corner.", also: ["Baseball Stars Colour", "Baseball Stars"], hue: 0.36, goodFor: "a sunny day"),
        .init(rank: 25, title: "Ganbare Neo Poke-Kun", year: 2000, developer: "SNK", genre: "Odds and ends", blurb: "A little man lives in your console. Leave him be, and he makes you games, and not all of them good. There’s nothing else like it.", also: ["Ganbare Neo Poke Kun", "Neo Poke-kun"], hue: 0.2, goodFor: "no reason at all"),
    ]
}

/// A program that comes with MacPocket.
struct Included: Identifiable {
    let file: String, title: String, detail: String, about: String, hue: Double
    var id: String { file }
    var url: URL? { AppSettings.resource("programs/\(file)") }
    static let all: [Included] = [
        .init(file: "Hello.asm", title: "Hello", detail: "Demo · The least of things", about: "A ball, a bounce and a tune, in as little source as it takes. The one to start from.", hue: 0.55),
        .init(file: "Harbour.asm", title: "Harbour", detail: "Demo · In full colour", about: "Boats at their moorings, with a colour for every line of the sky and the water rippling under it. A changes the time of day.", hue: 0.06),
        .init(file: "Moth.asm", title: "Moth", detail: "Game · In colour", about: "Light every lamp in the garden before the night’s out, and mind the bats. A throws dust, Option stops the clock, and the best score’s kept in the cartridge.", hue: 0.12),
        .init(file: "Inchworm.asm", title: "Inchworm", detail: "Game · In greys", about: "For the first console: eat the leaves and the berries, get longer, and don’t bite yourself. Four gardens.", hue: 0.33),
    ]
}
