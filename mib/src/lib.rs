/// Minimal built-in RFC OID lookup table.
pub fn resolve_well_known_oid(oid: &str) -> Option<&'static str> {
    match oid.trim_start_matches('.') {
        "1.3.6.1.2.1.1.1.0" => Some("SNMPv2-MIB::sysDescr.0"),
        "1.3.6.1.2.1.1.2.0" => Some("SNMPv2-MIB::sysObjectID.0"),
        "1.3.6.1.2.1.1.3.0" => Some("SNMPv2-MIB::sysUpTime.0"),
        "1.3.6.1.2.1.1.5.0" => Some("SNMPv2-MIB::sysName.0"),
        "1.3.6.1.2.1.1.6.0" => Some("SNMPv2-MIB::sysLocation.0"),
        "1.3.6.1.6.3.1.1.4.1.0" => Some("SNMPv2-MIB::snmpTrapOID.0"),
        "1.3.6.1.6.3.1.1.5.1" => Some("SNMPv2-MIB::coldStart"),
        "1.3.6.1.6.3.1.1.5.2" => Some("SNMPv2-MIB::warmStart"),
        "1.3.6.1.6.3.1.1.5.3" => Some("IF-MIB::linkDown"),
        "1.3.6.1.6.3.1.1.5.4" => Some("IF-MIB::linkUp"),
        "1.3.6.1.6.3.1.1.5.5" => Some("SNMPv2-MIB::authenticationFailure"),
        "1.3.6.1.6.3.1.1.5.6" => Some("SNMPv2-MIB::egpNeighborLoss"),
        _ => None,
    }
}
