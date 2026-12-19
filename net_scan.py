#!/usr/bin/env python3
"""Netzwerk-Scan 192.168.8.0/24: IP, Hostname, offene Ports (fokus 22/SSH),
MAC-Adresse + Hersteller (OUI-Lookup)."""
import socket
import subprocess
import re
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from urllib.request import urlopen, Request
from urllib.error import URLError, HTTPError

NETWORK = "192.168.8"
PORTS = [22, 80, 443, 445, 3389, 8080]
TIMEOUT = 0.8
API_DELAY = 1.1  # macvendors.com erlaubt ca. 1 req/s


def ping(host):
    try:
        r = subprocess.run(
            ["ping", "-c", "1", "-W", "1", host],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2,
        )
        return r.returncode == 0
    except Exception:
        return False


def resolve(ip):
    try:
        name, _, _ = socket.gethostbyaddr(ip)
        return name
    except Exception:
        return "-"


def check_port(ip, port):
    try:
        with socket.create_connection((ip, port), timeout=TIMEOUT) as s:
            return port
    except Exception:
        return None


def parse_arp():
    """Liefert Dict {ip: mac_lower} aus der ARP-Tabelle."""
    arp = {}
    try:
        out = subprocess.check_output(["ip", "neigh"], text=True)
        for line in out.splitlines():
            m = re.match(r"(\d+\.\d+\.\d+\.\d+)\s+\S+\s+\S+\s+lladdr\s+([0-9a-fA-F:]{17})", line)
            if m:
                arp[m.group(1)] = m.group(2).lower()
    except Exception:
        pass
    return arp


def own_mac(interface="wlan0"):
    try:
        out = subprocess.check_output(["ip", "addr", "show", interface], text=True)
        m = re.search(r"link/ether\s+([0-9a-fA-F:]{17})", out)
        if m:
            return m.group(1).lower()
    except Exception:
        pass
    return None


def lookup_vendor(mac):
    """Hersteller über api.macvendors.com (OUI). Liefert '-' bei Fehler."""
    if not mac:
        return "-"
    clean = mac.replace(":", "").upper()
    url = f"https://api.macvendors.com/{clean}"
    try:
        req = Request(url, headers={"User-Agent": "webagent-net-scan"})
        with urlopen(req, timeout=8) as r:
            if r.status == 200:
                return r.read().decode("utf-8", errors="replace").strip() or "-"
    except (URLError, HTTPError, Exception):
        pass
    return "-"


def scan_host(ip):
    open_ports = []
    for p in PORTS:
        r = check_port(ip, p)
        if r:
            open_ports.append(r)
    return ip, resolve(ip), sorted(open_ports)


def main():
    hosts = [f"{NETWORK}.{i}" for i in range(1, 255)]

    print(f"Scanne {NETWORK}.0/24 (Ping + Ports {PORTS}) …")
    live = []
    with ThreadPoolExecutor(max_workers=64) as ex:
        futs = {ex.submit(ping, h): h for h in hosts}
        for fut in as_completed(futs):
            if fut.result():
                live.append(futs[fut])
    live.sort(key=lambda ip: tuple(int(x) for x in ip.split(".")))

    # ARP-Tabelle sofort auslesen, solange die Ping-Einträge noch frisch sind
    arp_table = parse_arp()
    my_mac = own_mac()
    results = []

    with ThreadPoolExecutor(max_workers=8) as ex:
        futs = {}
        for ip in live:
            futs[ex.submit(scan_host, ip)] = ip
        for fut in as_completed(futs):
            results.append(fut.result())

    # Hersteller sequenziell (API-Rate-Limit beachten)
    results.sort(key=lambda r: tuple(int(x) for x in r[0].split(".")))
    enriched = []
    for ip, name, ports in results:
        mac = arp_table.get(ip)
        if ip == f"{NETWORK}.107" and not mac:
            mac = my_mac  # eigener Rechner steht nicht in der ARP-Tabelle
        vendor = lookup_vendor(mac) if mac else "-"
        time.sleep(API_DELAY)
        enriched.append((ip, name, mac, vendor, ports))

    # Tabelle
    print(f"{'IP-Adresse':<16} | {'Hostname':<24} | {'MAC-Adresse':<18} | Hersteller | Ports")
    print("-" * 16 + "-|-" + "-" * 24 + "-|-" + "-" * 18 + "-|-" + "-" * 20 + "-|-" + "-" * 12)
    for ip, name, mac, vendor, ports in enriched:
        ssh = "SSH" if 22 in ports else ""
        ports_str = ", ".join(str(p) + (" (SSH)" if p == 22 else "") for p in ports) or "-"
        print(f"{ip:<16} | {name:<24} | {mac or '-':<18} | {vendor:<20} | {ports_str}")

    ssh_hosts = [r[0] for r in enriched if 22 in r[4]]
    print("\n---")
    if ssh_hosts:
        print(f"Port 22 (SSH) offen bei: {', '.join(ssh_hosts)}")
    else:
        print("Kein Host mit offenem Port 22 (SSH) gefunden.")


if __name__ == "__main__":
    main()
