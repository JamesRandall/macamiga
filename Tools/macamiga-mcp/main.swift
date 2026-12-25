import Foundation
import AmigaAgent
import AmigaKit

let help = """
macamiga-mcp: MacAmiga for AI agents (MCP) and editors (DAP), over standard input and output.

  macamiga-mcp --attach        Drive the Amiga in the MacAmiga window (the app must be open)
  macamiga-mcp                 Drive an Amiga of its own, without a window (an A500, until set_machine says)
  macamiga-mcp --dap           Be a debug adapter, for VS Code and other editors
  macamiga-mcp --dap --attach  …debugging in the MacAmiga window
"""

let arguments = Array(CommandLine.arguments.dropFirst())
func fail(_ s: String) -> Never { FileHandle.standardError.write(Data((s + "\n").utf8)); exit(1) }

if arguments.contains("--help") || arguments.contains("-h") {
    print(help)
} else if arguments.contains("--attach"), arguments.contains("--dap") {
    do { try DAPRelay.run() } catch { fail(error.localizedDescription) }
} else if arguments.contains("--attach") {
    MCPServer(tools: AppConnection(), instructions: agentInstructions).run()
} else {
    do {
        setenv("AMIGA_UTC_OFFSET", "\(TimeZone.current.secondsFromGMT())", 1)
        let machine = try HeadlessMachine(roms: AgentPaths.roms())
        if arguments.contains("--dap") {
            DAPServer(machine: machine).run()
        } else {
            MCPServer(tools: AmigaTools(machine: machine), instructions: agentInstructions).run()
        }
    } catch { fail(error.localizedDescription) }
}
