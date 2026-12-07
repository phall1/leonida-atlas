import Testing
@testable import LeonidaAtlas

/// The landing's numbers each say what they count (`answerSub` in `src/web/shell.ts`, test/landing.test.ts).
@Suite("Intent copy")
struct IntentCopyTests {
    @Test func everyNumberSaysWhatItCounts() {
        #expect(Intent.subtitle(.cars, figure: 441) == "441 cars, ranked by speed")
        #expect(Intent.subtitle(.scores, figure: 763) == "763 targets, ranked by take")
        #expect(Intent.subtitle(.flamingos, figure: 125) == "Found 0 of 125")
        #expect(Intent.subtitle(.flamingos, figure: 125, found: 12) == "Found 12 of 125")
        #expect(Intent.subtitle(.plan, figure: 5) == "5 chapters, planned")
        #expect(Intent.subtitle(.plan, figure: 5, chapter: 3) == "Chapter 3 of 5, planned")
    }

    @Test func noNumberKeepsTheStaticLine() {
        #expect(Intent.subtitle(.cars, figure: nil) == "Ranked by speed")
    }

    @Test func flamingosAlwaysHaveANumber() {
        #expect(Intent.flamingos.figure == Hunt.flamingoTotal)
    }
}
