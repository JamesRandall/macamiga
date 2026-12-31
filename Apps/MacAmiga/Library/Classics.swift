import Foundation

/// MacAmiga's Top 25: what to look out in the loft. It's a guide, not a
/// shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let publisher: String
    let genre: String
    let blurb: String
    let hue: Double
    var id: Int { rank }

    static func matching(title: String) -> Classic? {
        let plain = { (s: String) in s.lowercased().replacingOccurrences(of: #"\((side|disc|disk|tape|part).*"#, with: "", options: .regularExpression).replacingOccurrences(of: "^the ", with: "", options: .regularExpression).filter { $0.isLetter || $0.isNumber || $0 == "+" } }
        let t = plain(title)
        return all.first { plain($0.title) == t }
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "The Secret of Monkey Island", year: 1990, publisher: "Lucasfilm Games", genre: "Adventure", blurb: "Guybrush Threepwood wants to be a pirate. Insult swordfighting, a rubber chicken with a pulley in the middle, and the Amiga’s best Caribbean.", hue: 0.55),
        .init(rank: 2, title: "Sensible World of Soccer", year: 1994, publisher: "Renegade", genre: "Football", blurb: "Tiny players, huge depth: 1,500 teams, a twenty-year career, and a ball that does just what you meant.", hue: 0.33),
        .init(rank: 3, title: "Speedball 2", year: 1990, publisher: "Image Works", genre: "Sport", blurb: "Brutal Deluxe. The Bitmap Brothers’ steel arena, where winning’s good and three stretchers are better.", hue: 0.60),
        .init(rank: 4, title: "Lemmings", year: 1991, publisher: "Psygnosis", genre: "Puzzle", blurb: "A hundred green-haired walkers, eight skills, one exit. DMA Design’s masterpiece, and the Amiga’s most famous export.", hue: 0.38),
        .init(rank: 5, title: "Cannon Fodder", year: 1993, publisher: "Virgin", genre: "Action strategy", blurb: "War has never been so much fun, says the song, and then the hill fills up with graves.", hue: 0.28),
        .init(rank: 6, title: "The Settlers", year: 1993, publisher: "Blue Byte", genre: "Strategy", blurb: "Roads, woodcutters, bakers and knights: a whole little economy that’s a joy just to watch.", hue: 0.30),
        .init(rank: 7, title: "Another World", year: 1991, publisher: "Delphine", genre: "Adventure", blurb: "Éric Chahi’s polygon masterpiece: a physicist, a particle accelerator, a friend made without a word.", hue: 0.58),
        .init(rank: 8, title: "Turrican II", year: 1991, publisher: "Rainbow Arts", genre: "Run and gun", blurb: "Vast levels, a lightning whip and Chris Huelsbeck’s greatest soundtrack.", hue: 0.08),
        .init(rank: 9, title: "Worms", year: 1995, publisher: "Team17", genre: "Artillery", blurb: "Andy Davidson wrote it in Blitz Basic for a competition. Four teams, a sheep, and no mercy.", hue: 0.93),
        .init(rank: 10, title: "Defender of the Crown", year: 1986, publisher: "Cinemaware", genre: "Strategy", blurb: "The game that sold the machine: Saxon England as nobody’s television had ever shown it.", hue: 0.10),
        .init(rank: 11, title: "Pinball Dreams", year: 1992, publisher: "21st Century", genre: "Pinball", blurb: "Four tables, faultless physics, and demo-scene manners from Digital Illusions.", hue: 0.72),
        .init(rank: 12, title: "Shadow of the Beast", year: 1989, publisher: "Psygnosis", genre: "Action", blurb: "Thirteen layers of parallax and 128 colours. Very hard, and nobody minded, for looking at it.", hue: 0.02),
        .init(rank: 13, title: "Civilization", year: 1992, publisher: "MicroProse", genre: "Strategy", blurb: "From the first city to Alpha Centauri. One more turn.", hue: 0.13),
        .init(rank: 14, title: "Dungeon Master", year: 1988, publisher: "FTL", genre: "Role-playing", blurb: "Real time, real dread: you heard them before you saw them.", hue: 0.07),
        .init(rank: 15, title: "Populous", year: 1989, publisher: "Electronic Arts", genre: "God game", blurb: "Raise the land, flood the unbelievers. Peter Molyneux’s Bullfrog invents a genre.", hue: 0.45),
        .init(rank: 16, title: "Stunt Car Racer", year: 1989, publisher: "MicroStyle", genre: "Driving", blurb: "Geoff Crammond’s roller-coaster tracks, best with two Amigas and a null-modem cable.", hue: 0.02),
        .init(rank: 17, title: "Superfrog", year: 1993, publisher: "Team17", genre: "Platform", blurb: "A prince, a curse and a bottle of Lucozade. The A500’s fastest hero.", hue: 0.36),
        .init(rank: 18, title: "Alien Breed", year: 1991, publisher: "Team17", genre: "Shoot ’em up", blurb: "Corridors, key cards, and never enough ammunition. Bring a friend.", hue: 0.85),
        .init(rank: 19, title: "Elite II: Frontier", year: 1993, publisher: "Gametek", genre: "Space trading", blurb: "A galaxy, to scale, on one floppy disc. David Braben’s sequel lets you land on it.", hue: 0.65),
        .init(rank: 20, title: "Lotus Turbo Challenge 2", year: 1991, publisher: "Gremlin", genre: "Driving", blurb: "Fog, snow, a motorway at night, and up to four players.", hue: 0.16),
        .init(rank: 21, title: "The Chaos Engine", year: 1993, publisher: "Renegade", genre: "Run and gun", blurb: "A steam-powered Victorian England gone wrong, and two mercenaries to put it right.", hue: 0.09),
        .init(rank: 22, title: "Flashback", year: 1992, publisher: "Delphine", genre: "Adventure", blurb: "Rotoscoped leaps and a lost memory, on Titan.", hue: 0.42),
        .init(rank: 23, title: "Kick Off 2", year: 1990, publisher: "Anco", genre: "Football", blurb: "Dino Dini’s ball doesn’t stick to anyone’s feet, and that’s the genius of it.", hue: 0.31),
        .init(rank: 24, title: "Rainbow Islands", year: 1990, publisher: "Ocean", genre: "Platform", blurb: "Graftgold’s flawless conversion: walk on rainbows, then drop them on everybody.", hue: 0.88),
        .init(rank: 25, title: "Syndicate", year: 1993, publisher: "Electronic Arts", genre: "Strategy", blurb: "Four cyborgs in long coats, a persuadertron, and a city nobody’s going to miss.", hue: 0.62),
    ]
}
