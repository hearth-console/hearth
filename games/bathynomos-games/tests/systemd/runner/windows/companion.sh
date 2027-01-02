#!/bin/sh
# Takes a moment to write what it keeps, as a server with a database does.
trap 'sleep 1; echo kept > ~/kept; exit' TERM
echo ready
while :; do sleep 0.1; done
