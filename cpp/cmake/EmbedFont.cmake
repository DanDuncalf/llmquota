# cmake -DTOOL=... -DINPUT=font.ttf -DSYMBOL=name -DOUTPUT=name.inl -P EmbedFont.cmake
execute_process(COMMAND "${TOOL}" "${INPUT}" "${SYMBOL}"
  OUTPUT_FILE "${OUTPUT}"
  RESULT_VARIABLE rc)
if(NOT rc EQUAL 0)
  file(REMOVE "${OUTPUT}")
  message(FATAL_ERROR "binary_to_compressed_c failed for ${INPUT}")
endif()
