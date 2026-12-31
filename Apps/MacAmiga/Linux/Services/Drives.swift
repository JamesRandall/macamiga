extension Machine {
    /// A drive's name, as AmigaDOS has it.
    nonisolated static func drive(_ n: Int) -> String { "DF\(n):" }
}
