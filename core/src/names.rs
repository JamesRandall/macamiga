//! What Commodore called things: the custom chips' registers, the CIAs', and the main libraries' calls.

/// The custom chips' registers in order from DFF000, two bytes each; `-` where there isn't one.
const CUSTOM: &str = "BLTDDAT DMACONR VPOSR VHPOSR DSKDATR JOY0DAT JOY1DAT CLXDAT ADKCONR POT0DAT POT1DAT POTGOR SERDATR DSKBYTR INTENAR INTREQR \
DSKPTH DSKPTL DSKLEN DSKDAT REFPTR VPOSW VHPOSW COPCON SERDAT SERPER POTGO JOYTEST STREQU STRVBL STRHOR STRLONG \
BLTCON0 BLTCON1 BLTAFWM BLTALWM BLTCPTH BLTCPTL BLTBPTH BLTBPTL BLTAPTH BLTAPTL BLTDPTH BLTDPTL BLTSIZE BLTCON0L BLTSIZV BLTSIZH \
BLTCMOD BLTBMOD BLTAMOD BLTDMOD - - - - BLTCDAT BLTBDAT BLTADAT - SPRHDAT BPLHDAT DENISEID DSKSYNC \
COP1LCH COP1LCL COP2LCH COP2LCL COPJMP1 COPJMP2 COPINS DIWSTRT DIWSTOP DDFSTRT DDFSTOP DMACON CLXCON INTENA INTREQ ADKCON \
AUD0LCH AUD0LCL AUD0LEN AUD0PER AUD0VOL AUD0DAT - - AUD1LCH AUD1LCL AUD1LEN AUD1PER AUD1VOL AUD1DAT - - \
AUD2LCH AUD2LCL AUD2LEN AUD2PER AUD2VOL AUD2DAT - - AUD3LCH AUD3LCL AUD3LEN AUD3PER AUD3VOL AUD3DAT - - \
BPL1PTH BPL1PTL BPL2PTH BPL2PTL BPL3PTH BPL3PTL BPL4PTH BPL4PTL BPL5PTH BPL5PTL BPL6PTH BPL6PTL BPL7PTH BPL7PTL BPL8PTH BPL8PTL \
BPLCON0 BPLCON1 BPLCON2 BPLCON3 BPL1MOD BPL2MOD BPLCON4 CLXCON2 BPL1DAT BPL2DAT BPL3DAT BPL4DAT BPL5DAT BPL6DAT BPL7DAT BPL8DAT \
SPR0PTH SPR0PTL SPR1PTH SPR1PTL SPR2PTH SPR2PTL SPR3PTH SPR3PTL SPR4PTH SPR4PTL SPR5PTH SPR5PTL SPR6PTH SPR6PTL SPR7PTH SPR7PTL \
SPR0POS SPR0CTL SPR0DATA SPR0DATB SPR1POS SPR1CTL SPR1DATA SPR1DATB SPR2POS SPR2CTL SPR2DATA SPR2DATB SPR3POS SPR3CTL SPR3DATA SPR3DATB \
SPR4POS SPR4CTL SPR4DATA SPR4DATB SPR5POS SPR5CTL SPR5DATA SPR5DATB SPR6POS SPR6CTL SPR6DATA SPR6DATB SPR7POS SPR7CTL SPR7DATA SPR7DATB \
COLOR00 COLOR01 COLOR02 COLOR03 COLOR04 COLOR05 COLOR06 COLOR07 COLOR08 COLOR09 COLOR10 COLOR11 COLOR12 COLOR13 COLOR14 COLOR15 \
COLOR16 COLOR17 COLOR18 COLOR19 COLOR20 COLOR21 COLOR22 COLOR23 COLOR24 COLOR25 COLOR26 COLOR27 COLOR28 COLOR29 COLOR30 COLOR31 \
HTOTAL HSSTOP HBSTRT HBSTOP VTOTAL VSSTOP VBSTRT VBSTOP SPRHSTRT SPRHSTOP BPLHSTRT BPLHSTOP HHPOSW HHPOSR BEAMCON0 HSSTRT \
VSSTRT HCENTER DIWHIGH BPLHMOD SPRHPTH SPRHPTL BPLHPTH BPLHPTL - - - - - - FMODE -";
const CIA: [&str; 16] = ["PRA", "PRB", "DDRA", "DDRB", "TALO", "TAHI", "TBLO", "TBHI", "TODLO", "TODMID", "TODHI", "", "SDR", "ICR", "CRA", "CRB"];

pub fn custom_names() -> &'static [&'static str] {
    static T: std::sync::OnceLock<Vec<&str>> = std::sync::OnceLock::new();
    T.get_or_init(|| CUSTOM.split_whitespace().collect())
}
/// A register's name, by how far it is from DFF000.
pub fn custom(r: u16) -> Option<&'static str> {
    custom_names().get(r as usize / 2).copied().filter(|n| *n != "-")
}
/// Whatever's at an address in the chips.
pub fn hardware(a: u32) -> Option<String> {
    match a {
        0xDF_F000..=0xDF_F1FE if a & 1 == 0 => custom(a as u16 & 0x1FF).map(String::from),
        0xBF_D000..=0xBF_EFFF => {
            let (n, odd) = if a >> 12 & 1 != 0 && a & 1 == 0 { ("CIAB", 0) } else if a >> 12 & 1 == 0 && a & 1 != 0 { ("CIAA", 1) } else { return None };
            (a & 0xFF == odd && a >> 8 & 15 != 11).then(|| format!("{n}{}", CIA[a as usize >> 8 & 15]))
        }
        _ => None,
    }
}
pub fn address(name: &str) -> Option<u32> {
    let n = name.to_uppercase();
    if n == "CUSTOM" {
        return Some(0xDF_F000);
    }
    if let Some(i) = custom_names().iter().position(|x| *x == n && n != "-") {
        return Some(0xDF_F000 + i as u32 * 2);
    }
    let (base, r) = if let Some(r) = n.strip_prefix("CIAA") { (0xBF_E001, r) } else { (0xBF_D000, n.strip_prefix("CIAB")?) };
    CIA.iter().position(|x| *x == r && !r.is_empty()).map(|i| base + i as u32 * 0x100)
}

/// The calls of the libraries everything uses, from -30 down, six bytes apart.
const LIBRARIES: [(&str, &str); 4] = [
    ("exec.library", "Supervisor execPrivate1 execPrivate2 execPrivate3 execPrivate4 execPrivate5 execPrivate6 InitCode InitStruct MakeLibrary MakeFunctions FindResident InitResident Alert Debug Disable Enable Forbid Permit SetSR SuperState UserState SetIntVector AddIntServer RemIntServer Cause Allocate Deallocate AllocMem AllocAbs FreeMem AvailMem AllocEntry FreeEntry Insert AddHead AddTail Remove RemHead RemTail Enqueue FindName AddTask RemTask FindTask SetTaskPri SetSignal SetExcept Wait Signal AllocSignal FreeSignal AllocTrap FreeTrap AddPort RemPort PutMsg GetMsg ReplyMsg WaitPort FindPort AddLibrary RemLibrary OldOpenLibrary CloseLibrary SetFunction SumLibrary AddDevice RemDevice OpenDevice CloseDevice DoIO SendIO CheckIO WaitIO AbortIO AddResource RemResource OpenResource RawIOInit RawMayGetChar RawPutChar RawDoFmt GetCC TypeOfMem Procure Vacate OpenLibrary InitSemaphore ObtainSemaphore ReleaseSemaphore AttemptSemaphore ObtainSemaphoreList ReleaseSemaphoreList FindSemaphore AddSemaphore RemSemaphore SumKickData AddMemList CopyMem CopyMemQuick CacheClearU CacheClearE CacheControl CreateIORequest DeleteIORequest CreateMsgPort DeleteMsgPort ObtainSemaphoreShared AllocVec FreeVec CreatePool DeletePool AllocPooled FreePooled AttemptSemaphoreShared ColdReboot StackSwap"),
    ("dos.library", "Open Close Read Write Input Output Seek DeleteFile Rename Lock UnLock DupLock Examine ExNext Info CreateDir CurrentDir IoErr CreateProc Exit LoadSeg UnLoadSeg GetPacket QueuePacket DeviceProc SetComment SetProtection DateStamp Delay WaitForChar ParentDir IsInteractive Execute"),
    ("intuition.library", "OpenIntuition Intuition AddGadget ClearDMRequest ClearMenuStrip ClearPointer CloseScreen CloseWindow CloseWorkBench CurrentTime DisplayAlert DisplayBeep DoubleClick DrawBorder DrawImage EndRequest GetDefPrefs GetPrefs InitRequester ItemAddress ModifyIDCMP ModifyProp MoveScreen MoveWindow OffGadget OffMenu OnGadget OnMenu OpenScreen OpenWindow OpenWorkBench PrintIText RefreshGadgets RemoveGadget ReportMouse Request ScreenToBack ScreenToFront SetDMRequest SetMenuStrip SetPointer SetWindowTitles ShowTitle SizeWindow ViewAddress ViewPortAddress WindowToBack WindowToFront WindowLimits SetPrefs IntuiTextLength WBenchToBack WBenchToFront AutoRequest"),
    ("graphics.library", "BltBitMap BltTemplate ClearEOL ClearScreen TextLength Text SetFont OpenFont CloseFont AskSoftStyle SetSoftStyle AddBob AddVSprite DoCollision DrawGList InitGels InitMasks RemIBob RemVSprite SetCollision SortGList AddAnimOb Animate GetGBuffers InitGMasks DrawEllipse AreaEllipse LoadRGB4 InitRastPort InitVPort MrgCop MakeVPort LoadView WaitBlit SetRast Move Draw AreaMove AreaDraw AreaEnd WaitTOF QBlit InitArea SetRGB4 QBSBlit BltClear RectFill BltPattern ReadPixel WritePixel Flood PolyDraw SetAPen SetBPen SetDrMd InitView CBump CMove CWait VBeamPos InitBitMap ScrollRaster WaitBOVP GetSprite FreeSprite ChangeSprite MoveSprite LockLayerRom UnlockLayerRom SyncSBitMap CopySBitMap OwnBlitter DisownBlitter InitTmpRas AskFont AddFont RemFont AllocRaster FreeRaster AndRectRegion OrRectRegion NewRegion ClearRectRegion ClearRegion DisposeRegion FreeVPortCopLists FreeCopList ClipBlit XorRectRegion FreeCprList GetColorMap FreeColorMap GetRGB4 ScrollVPort UCopperListInit FreeGBuffers BltBitMapRastPort"),
];
/// The call at so far below a library's base.
pub fn call(library: &str, offset: i32) -> Option<&'static str> {
    if offset % 6 != 0 {
        return None;
    }
    match offset {
        -6 => return Some("Open"),
        -12 => return Some("Close"),
        -18 => return Some("Expunge"),
        _ => {}
    }
    let l = LIBRARIES.iter().find(|l| l.0 == library)?;
    l.1.split(' ').nth(usize::try_from((-offset - 30) / 6).ok().filter(|_| offset <= -30)?)
}

pub const VECTORS: [&str; 48] = [
    "reset (stack)", "reset", "bus error", "address error", "illegal instruction", "division by zero", "CHK", "TRAPV", "privilege violation", "trace", "line A", "line F", "", "coprocessor protocol", "format error", "uninitialised interrupt",
    "", "", "", "", "", "", "", "", "spurious interrupt", "level 1 interrupt", "level 2 interrupt", "level 3 interrupt", "level 4 interrupt", "level 5 interrupt", "level 6 interrupt", "level 7 interrupt",
    "TRAP #0", "TRAP #1", "TRAP #2", "TRAP #3", "TRAP #4", "TRAP #5", "TRAP #6", "TRAP #7", "TRAP #8", "TRAP #9", "TRAP #10", "TRAP #11", "TRAP #12", "TRAP #13", "TRAP #14", "TRAP #15",
];
pub fn vector(n: u8) -> String {
    match VECTORS.get(n as usize) {
        Some(v) if !v.is_empty() => (*v).into(),
        _ => format!("exception {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn right_places() {
        for (n, a) in [("COLOR00", 0xDFF180), ("DMACON", 0xDFF096), ("BPLCON0", 0xDFF100), ("SPR7DATB", 0xDFF17E), ("FMODE", 0xDFF1FC), ("BEAMCON0", 0xDFF1DC), ("DIWHIGH", 0xDFF1E4), ("BLTSIZE", 0xDFF058), ("AUD3VOL", 0xDFF0D8), ("DSKSYNC", 0xDFF07E), ("CIAAPRA", 0xBFE001), ("CIABICR", 0xBFDD00)] {
            assert_eq!(address(n), Some(a), "{n}");
            assert_eq!(hardware(a).as_deref(), Some(n));
        }
        for (l, o, n) in [("exec.library", -552, "OpenLibrary"), ("exec.library", -198, "AllocMem"), ("exec.library", -732, "StackSwap"), ("exec.library", -456, "DoIO"), ("dos.library", -198, "Delay"), ("dos.library", -222, "Execute"), ("intuition.library", -204, "OpenWindow"), ("intuition.library", -348, "AutoRequest"), ("graphics.library", -270, "WaitTOF"), ("graphics.library", -456, "OwnBlitter"), ("graphics.library", -606, "BltBitMapRastPort"), ("graphics.library", -354, "SetDrMd")] {
            assert_eq!(call(l, o), Some(n));
        }
    }
}
