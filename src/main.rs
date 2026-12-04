// Luminosità automatica: usa la webcam come sensore di luce e regola lo schermo via WMI.
// Build debug = console con log e intervallo breve, per tarare la curva. Build release = invisibile.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{thread, time::Duration};
use windows::{
    Win32::Media::MediaFoundation::*, Win32::System::Com::*,
    Win32::System::Rpc::*, Win32::System::Wmi::*, core::*,
};

const DEBUG: bool = cfg!(debug_assertions);
const INTERVALLO: Duration = Duration::from_secs(if DEBUG { 5 } else { 60 });
const FRAME_ASSESTAMENTO: u32 = 30; // l'esposizione automatica impiega qualche frame a stabilizzarsi

// Curva: luma webcam BUIO..LUCE -> luminosità MIN..MAX %. Tarala guardando i log della build debug.
const LUMA_BUIO: f32 = 40.0;
const LUMA_LUCE: f32 = 180.0;
const MIN: f32 = 15.0;
const MAX: f32 = 100.0;
const SOGLIA: u8 = 5; // sotto questa differenza non tocca lo schermo, evita sfarfallii
const SOGLIA_SBLOCCO: f32 = 45.0; // variazione di luma per uscire dalla pausa manuale
const CONFERME_SBLOCCO: u8 = 2; // letture consecutive oltre SOGLIA_SBLOCCO per evitare falsi sblocchi

#[derive(Default)]
struct Stato {
    ultimo: Option<u8>,
    pausa_luma: Option<f32>,
    conferme: u8,
}

impl Stato {
    fn aggiorna(&mut self, corrente: u8, luma: f32) -> Option<u8> {
        if self.ultimo.is_some_and(|u| corrente != u) {
            self.ultimo = Some(corrente);
            self.pausa_luma = Some(luma);
            self.conferme = 0;
            return None;
        }
        if let Some(rif) = self.pausa_luma {
            if (luma - rif).abs() >= SOGLIA_SBLOCCO {
                self.conferme += 1;
                if self.conferme < CONFERME_SBLOCCO {
                    return None;
                }
                self.pausa_luma = None;
                self.conferme = 0;
            } else {
                self.conferme = 0;
                return None;
            }
        }
        let obiettivo = curva(luma);
        if corrente.abs_diff(obiettivo) >= SOGLIA {
            Some(obiettivo)
        } else {
            self.ultimo = Some(corrente);
            None
        }
    }
}

fn curva(luma: f32) -> u8 {
    let t = ((luma - LUMA_BUIO) / (LUMA_LUCE - LUMA_BUIO)).clamp(0.0, 1.0);
    (MIN + t * (MAX - MIN)).round() as u8
}

/// Luminosità media del fotogramma (0..255).
fn misura() -> Result<f32> {
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut lista, mut n) = (std::ptr::null_mut(), 0u32);
        MFEnumDeviceSources(&attrs, &mut lista, &mut n)?;
        let devices = std::slice::from_raw_parts_mut(lista, n as usize);
        let prima = devices.first().cloned().flatten();
        devices.iter_mut().for_each(|d| *d = None); // rilascia i riferimenti prima di liberare l'array
        CoTaskMemFree(Some(lista as _));
        let source: IMFMediaSource = prima.ok_or(Error::from(MF_E_NOT_FOUND))?.ActivateObject()?;

        let luma = leggi_frame(&source);
        source.Shutdown().ok(); // rilascia subito la webcam (spia spenta)
        luma
    }
}

unsafe fn leggi_frame(source: &IMFMediaSource) -> Result<f32> {
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?; // converte qualunque formato in RGB32
        let reader = MFCreateSourceReaderFromMediaSource(source, &attrs)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let mt = MFCreateMediaType()?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(stream, None, &mt)?;

        let (mut ultimo, mut ricevuti) = (None, 0);
        for _ in 0..FRAME_ASSESTAMENTO * 4 {
            let (mut sample, mut flags) = (None, 0); // flags è obbligatorio, altrimenti E_POINTER
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if sample.is_some() {
                ultimo = sample;
                ricevuti += 1;
                if ricevuti >= FRAME_ASSESTAMENTO {
                    break;
                }
            }
        }
        let buf = ultimo.ok_or(Error::from(MF_E_END_OF_STREAM))?.ConvertToContiguousBuffer()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        buf.Lock(&mut p, None, Some(&mut len))?;
        let px = std::slice::from_raw_parts(p, len as usize);
        // BGRA; un pixel ogni 16 basta per la media
        let (somma, n) = px.chunks_exact(4).step_by(16).fold((0f64, 0u32), |(s, n), c| {
            (s + 0.114 * c[0] as f64 + 0.587 * c[1] as f64 + 0.299 * c[2] as f64, n + 1)
        });
        buf.Unlock()?;
        Ok((somma / n.max(1) as f64) as f32)
    }
}

unsafe fn connetti_wmi() -> Result<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let vuoto = BSTR::new();
        let svc = loc.ConnectServer(&"ROOT\\WMI".into(), &vuoto, &vuoto, &vuoto, 0, &vuoto, None)?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(svc)
    }
}

/// Legge la luminosità attuale del pannello interno (0..100).
fn leggi_luminosita() -> Result<u8> {
    unsafe {
        let svc = connetti_wmi()?;
        let lista = svc.ExecQuery(&"WQL".into(), &"SELECT CurrentBrightness FROM WmiMonitorBrightness".into(), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let (mut obj, mut n) = ([None], 0);
        lista.Next(WBEM_INFINITE, &mut obj, &mut n).ok()?;
        let obj = obj[0].take().ok_or(Error::from(HRESULT(WBEM_E_NOT_FOUND.0)))?;
        let mut val = VARIANT::default();
        obj.Get(w!("CurrentBrightness"), 0, &mut val, None, None)?;
        i32::try_from(&val).map(|v| v.clamp(0, 100) as u8)
    }
}

/// Imposta la luminosità del pannello interno (0..100).
fn imposta_luminosita(livello: u8) -> Result<()> {
    unsafe {
        let svc = connetti_wmi()?;

        let query = "SELECT * FROM WmiMonitorBrightnessMethods".into();
        let lista = svc.ExecQuery(&"WQL".into(), &query, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let (mut obj, mut n) = ([None], 0);
        lista.Next(WBEM_INFINITE, &mut obj, &mut n).ok()?;
        let obj = obj[0].take().ok_or(Error::from(HRESULT(WBEM_E_NOT_FOUND.0)))?;
        let mut path = VARIANT::default();
        obj.Get(w!("__PATH"), 0, &mut path, None, None)?;

        let mut classe = None;
        svc.GetObject(&"WmiMonitorBrightnessMethods".into(), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut classe), None)?;
        let mut firma = None;
        classe.unwrap().GetMethod(w!("WmiSetBrightness"), 0, &mut firma, std::ptr::null_mut())?;
        let args = firma.unwrap().SpawnInstance(0)?;
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(livello as i32), 0)?;
        svc.ExecMethod(&BSTR::try_from(&path)?, &"WmiSetBrightness".into(), WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None)
    }
}

fn main() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
    }
    let mut stato = Stato::default();
    loop {
        // webcam occupata da un'altra app o assente: salta il giro
        match (leggi_luminosita(), misura()) {
            (Ok(corrente), Ok(luma)) => {
                if let Some(obiettivo) = stato.aggiorna(corrente, luma) {
                    match imposta_luminosita(obiettivo) {
                        Ok(()) => stato.ultimo = Some(obiettivo),
                        Err(e) => println!("impostazione fallita: {e}"),
                    }
                }
                if let Some(rif) = stato.pausa_luma {
                    println!("luma {luma:.1}  schermo {corrente}%  [in pausa, rif {rif:.1}, sblocco {}/{CONFERME_SBLOCCO}]", stato.conferme);
                } else {
                    println!("luma {luma:.1} -> obiettivo {}%  schermo {:?}", curva(luma), stato.ultimo);
                }
            }
            (Err(e), _) => println!("lettura luminosità fallita: {e}"),
            (_, Err(e)) => println!("misura fallita: {e}"),
        }
        thread::sleep(INTERVALLO);
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn curva_ai_limiti() {
        assert_eq!(curva(0.0), MIN as u8);
        assert_eq!(curva(255.0), MAX as u8);
        assert_eq!(curva((LUMA_BUIO + LUMA_LUCE) / 2.0), ((MIN + MAX) / 2.0).round() as u8);
    }

    #[test]
    fn normale_e_inizializzazione_all_avvio() {
        let mut s = Stato::default();
        let target = curva(110.0);
        // già entro SOGLIA all'avvio: non imposta ma memorizza `ultimo`
        assert_eq!(s.aggiorna(target, 110.0), None);
        assert_eq!(s.ultimo, Some(target));
        // scarto >= SOGLIA: restituisce nuovo obiettivo
        let nuovo = curva(180.0);
        assert_eq!(s.aggiorna(target, 180.0), Some(nuovo));
    }

    #[test]
    fn pausa_manuale_anche_di_uno_e_sblocco_con_conferme() {
        let mut s = Stato { ultimo: Some(50), ..Default::default() };
        // modifica manuale di +1: entra in pausa
        assert_eq!(s.aggiorna(51, 45.0), None);
        assert_eq!(s.pausa_luma, Some(45.0));
        // jitter sotto soglia: resta in pausa
        assert_eq!(s.aggiorna(51, 60.0), None);
        assert_eq!(s.conferme, 0);
        // singolo picco >= SOGLIA_SBLOCCO: conta 1/2, resta in pausa
        assert_eq!(s.aggiorna(51, 100.0), None);
        assert_eq!(s.conferme, 1);
        // rientro sotto soglia: azzera conferme
        assert_eq!(s.aggiorna(51, 50.0), None);
        assert_eq!(s.conferme, 0);
        // due letture consecutive >= SOGLIA_SBLOCCO: sblocca e applica curva(140.0)
        assert_eq!(s.aggiorna(51, 140.0), None);
        assert_eq!(s.aggiorna(51, 140.0), Some(curva(140.0)));
        assert_eq!(s.pausa_luma, None);
    }

    #[test]
    fn nuova_modifica_manuale_in_pausa_riaggiorna_riferimento() {
        let mut s = Stato { ultimo: Some(51), pausa_luma: Some(45.0), conferme: 1 };
        assert_eq!(s.aggiorna(50, 120.0), None);
        assert_eq!(s.ultimo, Some(50));
        assert_eq!(s.pausa_luma, Some(120.0));
        assert_eq!(s.conferme, 0);
    }
}
