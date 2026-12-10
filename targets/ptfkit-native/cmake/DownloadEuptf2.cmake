include("${CMAKE_CURRENT_LIST_DIR}/Euptf2Weights.cmake")

if(NOT PTFKIT_EUPTF2_WEIGHTS_DIR)
    message(FATAL_ERROR "Set PTFKIT_EUPTF2_WEIGHTS_DIR to the download destination")
endif()

foreach(file IN LISTS PTFKIT_EUPTF2_FILES)
    set(destination "${PTFKIT_EUPTF2_WEIGHTS_DIR}/${file}")
    if(NOT EXISTS "${destination}")
        get_filename_component(directory "${destination}" DIRECTORY)
        file(MAKE_DIRECTORY "${directory}")
        file(DOWNLOAD
            "https://huggingface.co/${PTFKIT_EUPTF2_REPO}/resolve/${PTFKIT_EUPTF2_REVISION}/${file}"
            "${destination}.part" STATUS status TLS_VERIFY ON INACTIVITY_TIMEOUT 60
        )
        list(GET status 0 code)
        if(NOT code EQUAL 0)
            list(GET status 1 detail)
            message(FATAL_ERROR "Could not download EU-PTF v2 file ${file}: ${detail}")
        endif()
        file(RENAME "${destination}.part" "${destination}")
    endif()
endforeach()
