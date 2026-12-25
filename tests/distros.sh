#!/bin/sh
# Run a static factrs in stock distribution images and check the facts that matter most.
# Usage: tests/distros.sh <factrs binary>. Needs Docker and jq.
set -eu
binary=$(realpath "$1")
failed=0

check() { # image, os id, family, package manager
    json=$(docker run --rm --hostname web01.example.com -v "$binary:/factrs:ro" "$1" /factrs)
    if echo "$json" | jq -e --arg id "$2" --arg family "$3" --arg pm "$4" '
        .os.id == $id and .os.family == $family and .os.version_major != null
        and .system.package_manager == $pm
        and .system.virtualization == {kind: "container", type: "docker"}
        and .network.hostname == "web01" and .network.fqdn == "web01.example.com"
        and .network.default_ipv4.interface == "eth0"
        and .network.default_ipv4.gateway != null
        and .cpu.logical_cores > 0 and .memory.total_bytes > 0
        and (.mounts | keys) == ["/"]' >/dev/null
    then echo "ok   $1"
    else echo "FAIL $1"; echo "$json" | jq .; failed=1
    fi
}

check debian:12-slim debian debian apt
check ubuntu:24.04 ubuntu debian apt
check rockylinux:8 rocky redhat dnf
check rockylinux:9-minimal rocky redhat microdnf
check alpine:latest alpine alpine apk
exit $failed
