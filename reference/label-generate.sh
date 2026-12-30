#!/bin/bash
# label-generate.sh - Generate Brother P-Touch labels

# Default values
TEXT_MAX_WIDTH=600
MARGIN=20
CABLE_MARGIN=192
USE_LOGOS=true
CABLE_MODE=false
TAPE_HEIGHT=128
FONT_NAME="CaskaydiaCoveNerdFontPropo-SemiLightItalic"
COPIES=1  # NEW: default to 1 copy

# Parse command line arguments
while [[ $# -gt 0 ]]; do
    case $1 in
        --no-logo)
            USE_LOGOS=false
            shift
            ;;
        --text-pxl=*)
            TEXT_MAX_WIDTH="${1#*=}"
            shift
            ;;
        --margins-pxl=*)
            MARGIN="${1#*=}"
            shift
            ;;
        --cable)
            CABLE_MODE=true
            shift
            ;;
        --cable-pxl=*)
            CABLE_MARGIN="${1#*=}"
            shift
            ;;
        --font=*)
            FONT_NAME="${1#*=}"
            shift
            ;;
        --copies=*)  # NEW: parse --copies=n
            COPIES="${1#*=}"
            if ! [[ "$COPIES" =~ ^[1-9][0-9]*$ ]]; then
                echo "Error: --copies must be a positive integer"
                exit 1
            fi
            shift
            ;;
        *)
            echo "Unknown option: $1"
            echo "Usage: $0 [--no-logo] [--text-pxl=X] [--margins-pxl=Y] [--cable] [--cable-pxl=Z] [--font=FONTNAME] [--copies=N]"
            exit 1
            ;;
    esac
done

# Check for required label_desc.txt
if [[ ! -f "label_desc.txt" ]]; then
    echo "Error: label_desc.txt not found in current directory"
    exit 1
fi

# Find font file
FONT_PATH=$(find /usr/share/fonts ~/.fonts ~/.local/share/fonts -type f -name "${FONT_NAME}.ttf" -o -name "${FONT_NAME}.otf" 2>/dev/null | head -1)

if [[ -z "$FONT_PATH" ]]; then
    echo "Error: Font '${FONT_NAME}' not found"
    echo "Available fonts:"
    find /usr/share/fonts ~/.fonts ~/.local/share/fonts -type f \( -name "*.ttf" -o -name "*.otf" \) -exec basename {} .ttf \; -exec basename {} .otf \; 2>/dev/null | sort -u | head -20
    exit 1
fi

echo "Using font: $FONT_PATH"

# Read label text
LABEL_TEXT=$(cat label_desc.txt)

# Create temporary directory
TEMP_DIR=$(mktemp -d)
trap 'rm -rf "$TEMP_DIR"' EXIT

# Check for logo files
LOGO_START_EXISTS=false
LOGO_END_EXISTS=false

if [[ "$USE_LOGOS" == true ]]; then
    if [[ -f "logo_start.png" ]]; then
        LOGO_START_EXISTS=true
        echo "Processing logo_start.png..."
        magick logo_start.png -resize x${TAPE_HEIGHT} -monochrome "$TEMP_DIR/adj_logo_start.png"
    else
        echo "Warning: logo_start.png not found, proceeding without it"
    fi
    
    if [[ -f "logo_end.png" ]]; then
        LOGO_END_EXISTS=true
        echo "Processing logo_end.png..."
        magick logo_end.png -resize x${TAPE_HEIGHT} -monochrome "$TEMP_DIR/adj_logo_end.png"
    else
        echo "Warning: logo_end.png not found, proceeding without it"
    fi
fi

# Generate label text image
echo "Generating label text..."
magick -background white -fill black \
    -font "$FONT_PATH" \
    -pointsize 80 \
    -size ${TEXT_MAX_WIDTH}x \
    caption:"$LABEL_TEXT" \
    -trim +repage \
    -resize x120 \
    -gravity center -extent x${TAPE_HEIGHT} \
    -monochrome "$TEMP_DIR/label_desc.png"

# Create margin spacer
magick -size ${MARGIN}x${TAPE_HEIGHT} xc:white "$TEMP_DIR/margin.png"

# Build the final image by concatenating components
COMPONENTS=()

# Add start logo if it exists
if [[ "$LOGO_START_EXISTS" == true ]]; then
    COMPONENTS+=("$TEMP_DIR/adj_logo_start.png")
    COMPONENTS+=("$TEMP_DIR/margin.png")
fi

# Add label text
COMPONENTS+=("$TEMP_DIR/label_desc.png")

# Add cable mode duplicate if enabled
if [[ "$CABLE_MODE" == true ]]; then
    echo "Cable mode enabled, duplicating label text..."
    magick -size ${CABLE_MARGIN}x${TAPE_HEIGHT} xc:white "$TEMP_DIR/cable_margin.png"
    COMPONENTS+=("$TEMP_DIR/cable_margin.png")
    COMPONENTS+=("$TEMP_DIR/label_desc.png")
fi

# Add end logo if it exists
if [[ "$LOGO_END_EXISTS" == true ]]; then
    COMPONENTS+=("$TEMP_DIR/margin.png")
    COMPONENTS+=("$TEMP_DIR/adj_logo_end.png")
fi

# Concatenate all components
echo "Assembling final label..."
magick "${COMPONENTS[@]}" +append -monochrome label_output.png
chafa label_output.png
echo ""
echo "Done! Label saved as: label_output.png"
echo "Dimensions: $(identify -format "%wx%h" label_output.png)"
echo ""

# Interactive print prompt
while true; do
    read -p "Do you want to print this label now? (y/n): " yn </dev/tty
    case $yn in
        [Yy]* )
            echo "Printing label... ($COPIES cop$([ "$COPIES" -eq 1 ] && echo "y" || echo "ies"))"

            # NEW: Build the ptouch-print argument list.
            # Between each copy: --pad 10 --cut --pad 10
            # No cut after the final copy.
            PRINT_ARGS=()
            for (( i=1; i<=COPIES; i++ )); do
                PRINT_ARGS+=(--image label_output.png)
                if (( i < COPIES )); then
                    PRINT_ARGS+=(--pad 10 --cut --pad 10)
                fi
            done

            ptouch-print "${PRINT_ARGS[@]}"
            if [ $? -eq 0 ]; then
                echo "Print job sent successfully!"
            else
                echo "Error: Print job failed"
                exit 1
            fi
            break
            ;;
        [Nn]* )
            echo "Label saved but not printed."
            echo "To print later: ptouch-print --image label_output.png"
            break
            ;;
        * )
            echo "Please answer y or n."
            ;;
    esac
done
